//! Class and resource lookup: embedded library, jars, then directories.

use crate::vm::Global;
use std::collections::HashMap;

/// Where the bytes of an entry are. Archives stay mapped for the life of the process.
enum Entry {
    /// Alone, compressed or not. From a jar.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    Whole { data: &'static [u8], size: usize, deflated: bool },
    /// Part of a group compressed together: number of the group, and position inside.
    Grouped { group: usize, start: usize, size: usize },
}
/// Small classes compress much better together. A group is decompressed when one of them is needed.
struct Group { packed: &'static [u8], size: usize, content: Option<&'static [u8]> }

#[derive(Default)]
struct Sources {
    entries: HashMap<Vec<u8>, Entry>,
    groups: Vec<Group>,
    dirs: Vec<String>,
}
static SOURCES: Global<Option<Sources>> = Global::new(None);
fn sources() -> &'static mut Sources { unsafe { SOURCES.get().get_or_insert_with(Sources::default) } }

#[cfg(not(target_family = "wasm"))]
fn le16(b: &[u8], at: usize) -> Option<usize> { Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize) }
#[cfg(not(target_family = "wasm"))]
fn le32(b: &[u8], at: usize) -> Option<usize> { Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize) }
fn be16(b: &[u8], at: usize) -> Option<usize> { Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize) }
fn be32(b: &[u8], at: usize) -> Option<usize> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize) }

/// The first source to define a name wins, as on a class path.
fn add(name: &[u8], entry: Entry) {
    let name = name.strip_suffix(b".class").unwrap_or(name);
    sources().entries.entry(name.to_vec()).or_insert(entry);
}

#[cfg(not(target_family = "wasm"))]
/// Indexes a zip or jar through its central directory.
fn add_zip(b: &'static [u8]) -> Option<()> {
    let end = (0..=b.len().checked_sub(22)?).rev().find(|&i| b[i..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (le16(b, end + 10)?, le32(b, end + 16)?);
    for _ in 0..count {
        if !b.get(at..)?.starts_with(b"PK\x01\x02") { return None; }
        let (method, packed, size) = (le16(b, at + 10)?, le32(b, at + 20)?, le32(b, at + 24)?);
        let (name_len, extra, comment, local) = (le16(b, at + 28)?, le16(b, at + 30)?, le16(b, at + 32)?, le32(b, at + 42)?);
        let name = b.get(at + 46..at + 46 + name_len)?;
        let start = local + 30 + le16(b, local + 26)? + le16(b, local + 28)?;
        let data = b.get(start..start + packed)?;
        if !name.ends_with(b"/") && matches!(method, 0 | 8) { add(name, Entry::Whole { data, size, deflated: method == 8 }); }
        at += 46 + name_len + extra + comment;
    }
    Some(())
}

/// Indexes the embedded library, as written by tools/Pack.java: [u32 index size][u32 packed size][index][groups].
/// The index lists the groups: [u16 number of classes], for each [u16 length][name][u32 size], then [u32 packed size].
/// Whatever has the same size once packed is stored as is. Archives can follow each other.
pub fn add_library(b: &'static [u8]) -> Option<()> {
    let mut data = 0; // where the next piece is
    let mut piece = |n: usize| { data += n; b.get(data - n..data) };
    while let Some(head) = piece(8) {
        let (size, packed) = (be32(head, 0)?, be32(head, 4)?);
        let index = unpack(piece(packed)?, size, packed != size)?;
        let mut at = 0;
        while at < index.len() {
            let count = be16(index, at)?;
            at += 2;
            let (group, mut start) = (sources().groups.len(), 0);
            for _ in 0..count {
                let n = be16(index, at)?;
                let (name, size) = (index.get(at + 2..at + 2 + n)?, be32(index, at + 2 + n)?);
                add(name, Entry::Grouped { group, start, size });
                start += size;
                at += 6 + n;
            }
            sources().groups.push(Group { packed: piece(be32(index, at)?)?, size: start, content: None });
            at += 4;
        }
    }
    Some(())
}

#[cfg(not(target_family = "wasm"))]
/// Adds a class path element: a directory or a jar.
pub fn add_path(p: &str) {
    if !p.ends_with(".jar") { return sources().dirs.push(p.to_string()); }
    let ok = std::fs::read(p).ok().and_then(|b| add_zip(Box::leak(b.into_boxed_slice())));
    if ok.is_none() { eprintln!("mjvm: cannot read {p}"); }
}

/// Decompresses a raw or zlib stream which may be followed by other data. Returns the output and the size of the stream.
pub fn inflate(input: &[u8], raw: bool) -> Option<(Vec<u8>, usize)> {
    use miniz_oxide::inflate::{core::{decompress, inflate_flags::*, DecompressorOxide}, TINFLStatus};
    let flags = TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF | if raw { 0 } else { TINFL_FLAG_PARSE_ZLIB_HEADER };
    let mut state = Box::<DecompressorOxide>::default();
    let mut out = vec![0; (input.len() * 4).max(256)];
    let (mut read, mut written) = (0, 0);
    loop {
        let (status, i, o) = decompress(&mut state, &input[read..], &mut out, written, flags);
        read += i;
        written += o;
        match status {
            TINFLStatus::Done => { out.truncate(written); return Some((out, read)); }
            TINFLStatus::HasMoreOutput => out.resize(out.len() * 2, 0),
            _ => return None,
        }
    }
}

/// Contents of a compressed entry, or of one that is stored as is. Kept forever.
fn unpack(data: &'static [u8], size: usize, deflated: bool) -> Option<&'static [u8]> {
    if !deflated { return Some(data); }
    let v = miniz_oxide::inflate::decompress_to_vec_with_limit(data, size).ok()?;
    (v.len() == size).then(|| &*Box::leak(v.into_boxed_slice()))
}

/// Finds a class (internal name, no suffix) or a resource.
/// The result lives forever: classes keep pointers into their bytes.
pub fn find(name: &[u8], class: bool) -> Option<&'static [u8]> {
    let s = sources();
    match s.entries.get(name) {
        Some(&Entry::Whole { data, size, deflated }) => return unpack(data, size, deflated),
        Some(&Entry::Grouped { group, start, size }) => {
            let g = &mut s.groups[group];
            if g.content.is_none() { g.content = unpack(g.packed, g.size, g.packed.len() != g.size); }
            return g.content?.get(start..start + size);
        }
        None => {}
    }
    let name = std::str::from_utf8(name).ok()?;
    sources().dirs.iter().find_map(|d| std::fs::read(format!("{d}/{name}{}", if class { ".class" } else { "" })).ok())
        .map(|v| &*Box::leak(v.into_boxed_slice()))
}
