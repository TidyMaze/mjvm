//! Class and resource lookup: embedded library, jars, then directories.

use crate::vm::{bytes, Global};
use std::collections::HashMap;
use std::ffi::{c_char, c_int};

/// Where the bytes of an entry are. Archives stay mapped for the life of the process.
struct Entry {
    data: &'static [u8],
    size: usize,
    deflated: bool,
}

#[derive(Default)]
struct Sources {
    entries: HashMap<Vec<u8>, Entry>,
    dirs: Vec<String>,
}
static SOURCES: Global<Option<Sources>> = Global::new(None);
fn sources() -> &'static mut Sources { unsafe { SOURCES.get().get_or_insert_with(Sources::default) } }

fn le16(b: &[u8], at: usize) -> Option<usize> { Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize) }
fn le32(b: &[u8], at: usize) -> Option<usize> { Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize) }
fn be32(b: &[u8], at: usize) -> Option<usize> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize) }

/// The first source to define a name wins, as on a class path.
fn add(name: &[u8], data: &'static [u8], size: usize, deflated: bool) {
    let name = name.strip_suffix(b".class").unwrap_or(name);
    sources().entries.entry(name.to_vec()).or_insert(Entry { data, size, deflated });
}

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
        if !name.ends_with(b"/") && matches!(method, 0 | 8) { add(name, data, size, method == 8); }
        at += 46 + name_len + extra + comment;
    }
    Some(())
}

/// Indexes the embedded library, as written by tools/Pack.java:
/// repeated [u16 length][name][u32 packed size][u32 size][bytes].
pub fn add_library(b: &'static [u8]) -> Option<()> {
    let mut at = 0;
    while at < b.len() {
        let n = u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
        let (name, packed, size) = (b.get(at + 2..at + 2 + n)?, be32(b, at + 2 + n)?, be32(b, at + 6 + n)?);
        at += 10 + n;
        add(name, b.get(at..at + packed)?, size, packed != size);
        at += packed;
    }
    Some(())
}

/// Adds a class path element: a directory or a jar.
pub fn add_path(p: &str) {
    if !p.ends_with(".jar") { return sources().dirs.push(p.to_string()); }
    let ok = std::fs::read(p).ok().and_then(|b| add_zip(Box::leak(b.into_boxed_slice())));
    if ok.is_none() { eprintln!("mjvm: cannot read {p}"); }
}

/// Finds a class (internal name, no suffix) or a resource.
/// The result lives forever: classes keep pointers into their bytes.
pub fn find(name: &[u8], class: bool) -> Option<&'static [u8]> {
    if let Some(e) = sources().entries.get(name) {
        if !e.deflated { return Some(e.data); }
        let v = miniz_oxide::inflate::decompress_to_vec_with_limit(e.data, e.size).ok()?;
        return (v.len() == e.size).then(|| &*Box::leak(v.into_boxed_slice()));
    }
    let name = std::str::from_utf8(name).ok()?;
    sources().dirs.iter().find_map(|d| std::fs::read(format!("{d}/{name}{}", if class { ".class" } else { "" })).ok())
        .map(|v| &*Box::leak(v.into_boxed_slice()))
}

/// C entry point, until everything is ported.
#[no_mangle]
pub unsafe extern "C" fn findres(name: *const c_char, class: c_int, len: *mut u32) -> *const u8 {
    match find(bytes(name), class != 0) {
        Some(b) => { *len = b.len() as u32; b.as_ptr() }
        None => std::ptr::null(),
    }
}
