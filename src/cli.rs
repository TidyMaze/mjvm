//! Command line.

use crate::vm::vm as state;
use crate::{class, cores, fatal, heap, interp, native, zip, LIBRARY};
use std::ffi::OsString;
use std::process::exit;
use std::time::Duration;

const USAGE: &str = "usage: mjvm [-cp dir|x.jar[:...]] [-Xint] [-Xmx512m] [-XX:ActiveProcessorCount=N] [-verbose:gc] Class [args]\n       mjvm [options] -jar x.jar [args]";


const CORES: &str = "-XX:ActiveProcessorCount=";

struct Options {
    heap: u64,
    jit: bool,
    trace: i32,
    cores: usize,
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
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut o = Options { heap: 2 << 30, jit: true, trace: 0, cores, main: String::new(), args: vec![] };
    let mut class_path = false;
    o.main = loop {
        let a = args.next()?;
        match a.as_str() {
            "-cp" | "-classpath" => { args.next()?.split(':').for_each(zip::add_path); class_path = true; }
            "-jar" => { let jar = args.next()?; zip::add_path(&jar); class_path = true; break main_class_of(&jar)?; }
            "-Xint" => o.jit = false,
            "-verbose:gc" => o.trace = 1,
            "-verbose:jit" => o.trace = 2, // and gc
            _ if a.starts_with(CORES) => o.cores = a[CORES.len()..].parse().ok()?,
            _ if a.starts_with("-Xmx") => o.heap = parse_size(&a[4..])?,
            _ if a.starts_with('-') => return None,
            _ => break a,
        }
    };
    if !class_path { zip::add_path("."); }
    o.args = args.collect();
    Some(o)
}

pub fn main() {
    zip::add_library(LIBRARY).unwrap_or_else(|| fatal("corrupt embedded library"));
    let Some(o) = parse_args() else { eprintln!("{USAGE}"); exit(2) };
    heap::init(o.heap);
    unsafe {
        state.jit = o.jit as i32;
        state.trace = o.trace;
        if let Err(e) = interp::boot(&o.main, &o.args) { fatal(&e); }
        cores::setup(o.cores);
        drive()
    }
}

/// Runs Java threads on the current system thread until the program ends.
pub unsafe fn drive() -> ! {
    loop {
        match interp::run(0) {
            0 => break,
            -2 => {
                let _held = cores::hold();
                eprintln!("mjvm: deadlock, every thread is waiting");
                exit(3);
            }
            ms => std::thread::sleep(Duration::from_millis(ms.max(0) as u64)),
        }
    }
    let _held = cores::hold();
    native::flush();
    let failed = class::find_field(class::load_class(b"java/lang/Thread"), "failed");
    exit((*failed).sv.i);
}
