//! When to compile, and how to get in and out of compiled code. The compiler itself is still ../src/jit.c.

use crate::op::Op;
use crate::vm::*;
use std::ffi::{c_int, c_void};

/// Calls plus loop iterations before a method is compiled.
const HOT: u32 = 400;

#[derive(Clone, Copy)]
pub struct Entry(*mut c_void);

/// Why compiled code stopped.
pub enum Exit {
    /// Continue at `vm.pc` in frame `vm.r`.
    Interpret,
    /// Call the method whose frame is ready at `vm.r`.
    Enter,
    /// The outermost compiled method returned `vm.ret` to frame `vm.r`.
    Returned,
    /// A native method returned, with an exception or a thread to suspend.
    Native,
    /// Not entered: recompilation failed.
    Refused,
}

extern "C" {
    fn jit_init() -> c_int;
    fn jit_compile(m: *mut Method) -> c_int;
    fn jit_enter(code: *mut c_void, r: *mut Val) -> c_int;
    fn jit_addr(m: *mut Method, off: u32) -> *mut c_void;
}

pub unsafe fn init() { jit_init(); }

unsafe fn worth_compiling(m: &mut Method) -> bool {
    m.hot += 1;
    m.hot > HOT && vm.jit != 0 && m.nojit == 0
}
/// Counts a call. Returns the compiled code of the method, if any.
pub unsafe fn on_call(m: *mut Method) -> Option<Entry> {
    let m = &mut *m;
    if !m.jmap.is_null() || (worth_compiling(m) && jit_compile(m) != 0) { Some(Entry(m.jcode.cast())) } else { None }
}
/// Compiled code that can take over at `pc`: loop headers and return points.
pub unsafe fn entry_at(m: *mut Method, pc: *mut Ins) -> Option<Entry> {
    if (*m).jmap.is_null() { return None; }
    let off = *(*m).jmap.add(pc.offset_from((*m).ins) as usize);
    (off != 0).then(|| Entry(jit_addr(m, off)))
}
/// Counts a loop iteration, and enters compiled code if there is some.
pub unsafe fn on_backedge(m: *mut Method, pc: *mut Ins) -> Option<Entry> {
    if (*m).jmap.is_null() {
        if worth_compiling(&mut *m) { jit_compile(m); }
        return None;
    }
    let e = entry_at(m, pc);
    if e.is_none() { (*m).hot += 1; }
    e
}
/// Bookkeeping after `Exit::Interpret`: an exit from an inlined body counts for the method it was inlined in.
pub unsafe fn on_exit(pc: *mut Ins) {
    if vm.outer.is_null() { return; }
    if (*pc).op >= Op::RGETF as u16 { (*vm.outer).exits += 1; }
    (*vm.outer).hot += 1;
    vm.outer = std::ptr::null_mut();
}

pub unsafe fn run(mut e: Entry, m: *mut Method, r: *mut Val, pc: *mut Ins) -> Exit {
    let f = &mut *m;
    // Instructions that were unresolved at compile time are permanent exits: compile again once they
    // are resolved, waiting twice as long each time.
    if f.exits > 0 && f.hot > HOT + (60 << f.gen) && f.nojit == 0 {
        if jit_compile(m) == 0 {
            f.jcode = jstub_enter;
            return Exit::Refused;
        }
        match if pc == f.ins { Some(Entry(f.jcode.cast())) } else { entry_at(m, pc) } { Some(n) => e = n, None => return Exit::Refused }
    }
    match jit_enter(e.0, r) { 0 => Exit::Interpret, 1 => Exit::Enter, 2 => Exit::Returned, _ => Exit::Native }
}
