//! mjvm: a compact JVM.
//!
//! Bytecode is translated to register code, interpreted, then compiled when hot.

#![allow(const_item_mutation)] // `vm` stands for the state of the current carrier: see `vm::Current`

#[cfg(target_arch = "x86_64")]
mod asm_x64;
#[cfg(any(target_arch = "aarch64", test))]
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
mod asm_arm64;
mod bridge;
mod class;
#[cfg(not(target_family = "wasm"))]
mod cli;
mod cores;
mod heap;
mod interp;
mod io;
#[cfg_attr(not(any(target_arch = "x86_64", target_arch = "aarch64", target_family = "wasm")), allow(dead_code))]
mod ir;
mod jit;
#[cfg(target_arch = "aarch64")]
mod jit_arm64;
#[cfg(target_family = "wasm")]
mod jit_wasm;
#[cfg(target_arch = "x86_64")]
mod jit_x64;
mod native;
mod op;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
mod regalloc;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
mod runtime;
#[cfg(not(target_family = "wasm"))]
mod scalar;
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
