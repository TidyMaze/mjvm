//! mjvm: a compact JVM.
//!
//! `heap`, `class`, `zip` and `native` are Rust. The bytecode translator, the interpreter
//! and the JIT are still the C files in `../src`, linked in by `build.rs`.
#![allow(static_mut_refs)] // the VM state is one C-layout struct, used by a single OS thread

mod class;
mod heap;
mod native;
mod vm;
mod zip;

use std::ffi::{CString, OsString};
use std::process::exit;
use std::time::Duration;
use vm::vm as state;

static LIBRARY: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../out/lib.bin"));
const USAGE: &str = "usage: mjvm [-cp dir|x.jar[:...]] [-Xint] [-Xmx512m] [-verbose:gc] Class [args]\n       mjvm [options] -jar x.jar [args]";

pub fn fatal(msg: &str) -> ! {
    eprintln!("mjvm: {msg}");
    exit(1)
}

struct Options {
    heap: u64,
    jit: bool,
    trace: bool,
    main: String,
    args: Vec<String>,
}

/// Parses `-Xmx` sizes such as 64m or 2g.
fn parse_size(s: &str) -> Option<u64> {
    let digits = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let shift = match &s[digits.len()..] { "" => 0, "k" | "K" => 10, "m" | "M" => 20, "g" | "G" => 30, _ => return None };
    digits.parse::<u64>().ok()?.checked_shl(shift).map(|n| n.max(8 << 20))
}

fn main_class_of(jar: &str) -> Option<String> {
    let manifest = String::from_utf8_lossy(zip::find(b"META-INF/MANIFEST.MF", false)?);
    let name = manifest.lines().find_map(|l| l.strip_prefix("Main-Class: ").map(|m| m.trim().to_string()));
    name.or_else(|| fatal(&format!("no Main-Class in {jar}")))
}

fn parse_args() -> Option<Options> {
    let mut args = std::env::args_os().skip(1).map(|a: OsString| a.to_string_lossy().into_owned());
    let mut o = Options { heap: 2 << 30, jit: true, trace: false, main: String::new(), args: vec![] };
    let mut class_path = false;
    o.main = loop {
        let a = args.next()?;
        match a.as_str() {
            "-cp" | "-classpath" => { args.next()?.split(':').for_each(zip::add_path); class_path = true; }
            "-jar" => { let jar = args.next()?; zip::add_path(&jar); class_path = true; break main_class_of(&jar)?; }
            "-Xint" => o.jit = false,
            "-verbose:gc" => o.trace = true,
            _ if a.starts_with("-Xmx") => o.heap = parse_size(&a[4..])?,
            _ if a.starts_with('-') => return None,
            _ => break a,
        }
    };
    if !class_path { zip::add_path("."); }
    o.args = args.collect();
    Some(o)
}

fn main() {
    zip::add_library(LIBRARY).unwrap_or_else(|| fatal("corrupt embedded library"));
    let Some(o) = parse_args() else { eprintln!("{USAGE}"); exit(2) };
    heap::init(o.heap);
    let c = |s: &String| CString::new(s.as_str()).unwrap_or_else(|_| fatal("NUL byte in an argument"));
    let args: Vec<CString> = o.args.iter().map(c).collect();
    let argv: Vec<_> = args.iter().map(|a| a.as_ptr()).collect();
    unsafe {
        state.jit = o.jit as i32;
        state.trace = o.trace as i32;
        if vm::vm_boot(c(&o.main).as_ptr(), argv.len() as i32, argv.as_ptr()) != 0 { exit(1); }
        loop {
            match vm::vm_run(0) {
                0 => break,
                -2 => { eprintln!("mjvm: deadlock, every thread is waiting"); exit(3); }
                ms => std::thread::sleep(Duration::from_millis(ms.max(0) as u64)),
            }
        }
        native::flush();
        let failed = class::find_field(class::load_class(b"java/lang/Thread"), "failed");
        exit((*failed).sv.i);
    }
}
