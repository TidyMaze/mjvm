//! mjvm: a compact JVM.
//!
//! Bytecode is translated to register code, interpreted, then compiled when hot.
#![allow(static_mut_refs)] // the VM state is one C-layout struct, used by a single OS thread

#[cfg(target_arch = "x86_64")]
mod asm;
mod bridge;
mod class;
#[cfg(not(target_family = "wasm"))]
mod cli;
mod heap;
mod interp;
mod io;
#[cfg_attr(not(any(target_arch = "x86_64", target_family = "wasm")), allow(dead_code))]
mod ir;
mod jit;
#[cfg(target_family = "wasm")]
mod jit_wasm;
#[cfg(target_arch = "x86_64")]
mod jit_x64;
mod native;
mod op;
mod thread;
mod translate;
mod vm;
#[cfg(target_family = "wasm")]
mod web;
mod zip;

/// The Java library, compiled and packed by the Makefile.
static LIBRARY: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/out/lib.bin"));

pub fn fatal(msg: &str) -> ! {
    eprintln!("mjvm: {msg}");
    std::process::exit(1)
}

#[cfg(not(target_family = "wasm"))]
fn main() { cli::main(); }
/// The page calls the functions exported by `web` instead.
#[cfg(target_family = "wasm")]
fn main() {}
