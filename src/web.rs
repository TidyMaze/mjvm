//! Functions the page calls (see `web/mjvm.js`).
//!
//! Java runs in slices of a few milliseconds, so that the page stays responsive.

use crate::vm::vm;
use crate::{heap, interp, native, zip, LIBRARY};
use std::ffi::{c_char, CStr};

const HEAP: u64 = 192 << 20;

/// Memory for the page to write arguments to. Never freed.
#[no_mangle]
pub extern "C" fn vm_alloc(n: usize) -> *mut u8 { vec![0; n].leak().as_mut_ptr() }

/// Loads classes from an archive in the format of `tools/Pack.java`, and gets ready to run `main`.
/// Returns 0, or 1 after printing an error.
#[no_mangle]
pub unsafe extern "C" fn vm_start(archive: *const u8, len: usize, main: *const c_char) -> i32 {
    heap::init(HEAP);
    let archives = [std::slice::from_raw_parts(archive, len), LIBRARY];
    if archives.into_iter().any(|a| zip::add_library(a).is_none()) {
        eprintln!("mjvm: corrupt archive");
        return 1;
    }
    let started = interp::boot(&CStr::from_ptr(main).to_string_lossy(), &[]);
    native::flush();
    if let Err(e) = &started { eprintln!("mjvm: {e}"); }
    started.is_err() as i32
}
/// Runs for `ms` milliseconds. Returns what `interp::run` does.
#[no_mangle]
pub unsafe extern "C" fn vm_step(ms: i32) -> i32 {
    let r = interp::run(ms);
    native::flush();
    r
}
/// Turns the JIT on or off, before `vm_start`.
#[no_mangle]
pub unsafe extern "C" fn vm_jit(on: i32) { vm.jit = on; }
/// 1 traces collections, 2 compiled methods too.
#[no_mangle]
pub unsafe extern "C" fn vm_trace(level: i32) { vm.trace = level; }
/// Number of collections so far.
#[no_mangle]
pub unsafe extern "C" fn vm_gcs() -> i32 { heap::collections() as i32 }
