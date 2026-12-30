//! When to compile, and how to get in and out of compiled code. The compilers are in
//! `jit_x64`, `jit_arm64` and `jit_wasm`.

#[cfg(target_arch = "x86_64")]
use crate::jit_x64 as backend;
#[cfg(target_arch = "aarch64")]
use crate::jit_arm64 as backend;
#[cfg(target_family = "wasm")]
use crate::jit_wasm as backend;
use crate::cores::hold;
use crate::op::Op;
use crate::vm::*;

/// Calls plus loop iterations before a method is compiled.
/// More in WebAssembly, where each method is a module to load.
const HOT: u32 = if cfg!(target_family = "wasm") { 1500 } else { 400 };

/// Code, and where to start in it for backends that need a number.
#[derive(Clone, Copy)]
pub struct Entry(*mut u8, u32);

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

/// Elsewhere, everything is interpreted.
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64", target_family = "wasm")))]
mod backend {
    use crate::vm::*;
    pub const EXIT_INTERPRET: i32 = 0;
    pub const EXIT_ENTER: i32 = 1;
    pub const EXIT_RETURNED: i32 = 2;
    pub unsafe fn init() -> bool { false }
    pub unsafe fn compile(_: *mut Method) -> bool { false }
    pub unsafe fn entry(m: *mut Method, _: u32) -> (*mut u8, u32) { ((*m).jcode, 0) }
    pub unsafe fn enter(_: *mut u8, _: u32, _: *mut Val) -> i32 { EXIT_INTERPRET }
}

pub unsafe fn init() { if !backend::init() { vm.jit = 0; } }

/// Compiles a method, unless another thread did since `known`, its table of entries, was read.
unsafe fn compile(m: *mut Method, known: *mut u32) -> bool {
    let _held = hold();
    if (*m).jmap != known { return !(*m).jmap.is_null(); }
    (*m).exits = 0;
    if !(*m).jmap.is_null() {
        // Compiled before: next time, wait twice as long.
        (*m).hot = HOT + 1;
        (*m).gen = ((*m).gen + 1).min(16);
    }
    let done = backend::compile(m);
    if !done {
        (*m).nojit = 1;
        (*m).jmap = std::ptr::null_mut();
    }
    done
}

unsafe fn worth_compiling(m: &mut Method) -> bool {
    m.hot = m.hot.wrapping_add(1);
    m.hot > HOT && vm.jit != 0 && m.nojit == 0
}
/// Shortcut for the usual case of `on_call` and `on_backedge`: if the method just stays interpreted,
/// counts the event and returns true.
#[inline(always)]
pub unsafe fn stays_cold(m: *mut Method) -> bool {
    let cold = (*m).jmap.is_null() && ((*m).hot < HOT || vm.jit == 0);
    if cold { (*m).hot = (*m).hot.wrapping_add(1); }
    cold
}
/// Counts a call. Returns the compiled code of the method, if any.
pub unsafe fn on_call(m: *mut Method) -> Option<Entry> {
    let m = &mut *m;
    if !m.jmap.is_null() || (worth_compiling(m) && compile(m, std::ptr::null_mut())) { Some(Entry(m.jcode, 0)) } else { None }
}
/// Compiled code that can take over at `pc`: loop headers and return points.
pub unsafe fn entry_at(m: *mut Method, pc: *mut Ins) -> Option<Entry> {
    let jmap = (&raw const (*m).jmap).read_volatile();
    if jmap.is_null() { return None; }
    let off = *jmap.add(pc.offset_from((*m).ins) as usize);
    (off != 0).then(|| { let (code, start) = backend::entry(m, off); Entry(code, start) })
}
/// Counts a loop iteration, and enters compiled code if there is some.
pub unsafe fn on_backedge(m: *mut Method, pc: *mut Ins) -> Option<Entry> {
    if (*m).jmap.is_null() {
        if worth_compiling(&mut *m) { compile(m, std::ptr::null_mut()); }
        return None;
    }
    let e = entry_at(m, pc);
    if e.is_none() { (*m).hot = (*m).hot.wrapping_add(1); }
    e
}
/// Bookkeeping after `Exit::Interpret`: an exit from an inlined body counts for the method it was inlined in.
pub unsafe fn on_exit(m: *mut Method, pc: *mut Ins) {
    (*m).hot = (*m).hot.wrapping_add(1);
    let mut left = m;
    if !vm.outer.is_null() {
        left = std::mem::replace(&mut vm.outer, std::ptr::null_mut());
        if (*pc).op >= Op::RGETF as u16 { (*left).exits += 1; }
        (*left).hot = (*left).hot.wrapping_add(1);
    }
    // Compiled callers would not notice that it is time to compile again.
    if is_outdated(&*left) { compile(left, (*left).jmap); }
}
/// Instructions that were unresolved at compile time are permanent exits: compile again once they
/// are resolved, waiting twice as long each time.
fn is_outdated(m: &Method) -> bool { m.exits > 0 && m.hot > HOT + (60 << m.gen) && m.nojit == 0 && !m.jmap.is_null() }

pub unsafe fn run(mut e: Entry, m: *mut Method, r: *mut Val, pc: *mut Ins) -> Exit {
    let f = &mut *m;
    if is_outdated(f) {
        if !compile(m, f.jmap) { return Exit::Refused; }
        match if pc == f.ins { Some(Entry(f.jcode, 0)) } else { entry_at(m, pc) } { Some(n) => e = n, None => return Exit::Refused }
    }
    match backend::enter(e.0, e.1, r) {
        backend::EXIT_INTERPRET => Exit::Interpret,
        backend::EXIT_ENTER => Exit::Enter,
        backend::EXIT_RETURNED => Exit::Returned,
        _ => Exit::Native,
    }
}
