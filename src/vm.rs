//! Data structures. Those that JIT-compiled code reads have a C layout, so that their offsets are known.
#![allow(dead_code)]

use std::sync::atomic::{AtomicU16, AtomicU32, Ordering::*};
use std::cell::UnsafeCell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::null_mut;

/// A Java value in a frame slot or a static field.
#[repr(C)]
#[derive(Clone, Copy)]
pub union Val {
    pub i: i32,
    pub j: i64,
    pub u: u64,
    pub f: f32,
    pub d: f64,
    pub a: *mut Obj,
    pub p: *mut c_void,
}

impl Val {
    pub const ZERO: Val = Val { u: 0 };
    // Narrow variants clear the upper half: the GC scans slots conservatively.
    pub fn int(i: i32) -> Val { Val { u: i as u32 as u64 } }
    pub fn bool(b: bool) -> Val { Val::int(b as i32) }
    pub fn long(j: i64) -> Val { Val { j } }
    pub fn float(f: f32) -> Val { Val { u: f.to_bits() as u64 } }
    pub fn double(d: f64) -> Val { Val { d } }
    pub fn obj(a: *mut Obj) -> Val { let mut v = Val::ZERO; v.a = a; v }
}

pub type Native = unsafe extern "C" fn(*mut Val) -> Val;

/// Object header. `lw`: bit 0 GC mark, bits 2-19 lock count, bits 20-31 owner thread.
/// Fields of plain objects start at `len`, which only arrays use as a length.
#[repr(C)]
pub struct Obj {
    pub cls: *mut Class,
    pub lw: u32,
    pub len: u32,
    #[cfg(target_pointer_width = "32")]
    pad: u32,
}

/// Offset of the first array element.
pub const DATA: usize = 16;
/// Offset of the first instance field.
pub const HDR: u32 = std::mem::offset_of!(Obj, len) as u32;

impl Obj {
    /// Pointer to an instance field.
    pub unsafe fn field<T>(this: *mut Obj, off: u32) -> *mut T { (this as *mut u8).add(off as usize) as *mut T }
    /// Pointer to the first array element.
    pub unsafe fn data<T>(this: *mut Obj) -> *mut T { (this as *mut u8).add(DATA) as *mut T }
    /// Array contents. The caller must know the element type.
    pub unsafe fn slice<'a, T>(this: *mut Obj) -> &'a mut [T] { std::slice::from_raw_parts_mut(Obj::data(this), (*this).len as usize) }
    /// Header word: 2 bits for the collector, contended, 17 bits of lock count, 12 bits of owner.
    pub unsafe fn lock_word<'a>(this: *mut Obj) -> &'a AtomicU32 { AtomicU32::from_ptr(&raw mut (*this).lw) }
    pub unsafe fn owner(this: *mut Obj) -> u32 { Obj::lock_word(this).load(Relaxed) >> 20 }
}

/// Constant pool entry. Tag 107 is a class reference that has been resolved.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Cp {
    pub tag: u8,
    pub x: u16,
    pub y: u16,
    pub v: CpVal,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union CpVal {
    pub i: i32,
    pub j: i64,
    pub s: *const c_char,
    pub k: *mut Class,
}

#[repr(C)]
pub struct Field {
    pub name: *const c_char,
    pub desc: *const c_char,
    pub flags: u16,
    pub off: u32,
    pub cls: *mut Class,
    pub sv: Val,
}

/// Exception table row, in bytecode offsets.
#[repr(C)]
pub struct Exc {
    pub start: u16,
    pub end: u16,
    pub handler: u16,
    pub ty: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ICallEntry {
    pub k: *mut Class,
    pub m: *mut Method,
}
/// Inline cache of an interface call site.
#[repr(C)]
pub struct ICall {
    pub im: *mut Method,
    /// Entries in use. They never change once written, class last.
    pub n: u32,
    pub e: [ICallEntry; 4],
}

#[repr(C)]
pub struct Method {
    pub jcode: *mut u8, // offset 0: read by JIT code
    pub cls: *mut Class,
    pub name: *const c_char,
    pub desc: *const c_char,
    pub func: Option<Native>,
    pub flags: u16,
    pub nslots: u16,
    pub ml: u16,
    pub ms: u16,
    pub nregs: u16,
    pub excreg: u16,
    pub vidx: i16,
    pub ret: c_char,
    pub nojit: u8,
    pub isclinit: u8,
    pub gen: u8,
    pub over: u8,
    /// Native that must hold the VM lock.
    pub locked: bool,
    pub code: *const u8,
    pub clen: u32,
    pub ex: *mut Exc,
    pub nex: c_int,
    pub lines: *const u8,
    pub nlines: c_int,
    pub ins: *mut Ins,
    pub nins: u32,
    pub bpc: *mut u16,
    pub rfp: *mut u8,
    pub ht: *mut i32,
    pub hot: u32,
    pub exits: u32,
    pub jmap: *mut u32,
}

/// One register-code instruction (16 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Ins {
    pub op: u16,
    pub a: u16,
    pub b: u16,
    pub c: u16,
    /// Constant, pointer, or immediate (low half) and jump displacement (high half).
    pub u: u64,
}
impl Ins {
    /// Turns an instruction into its resolved form. Others may be reading it: the opcode comes last.
    pub unsafe fn resolve(this: *mut Ins, op: u16, u: u64) {
        (&raw mut (*this).u).write_volatile(u);
        AtomicU16::from_ptr(&raw mut (*this).op).store(op, Release);
    }
    pub fn imm(&self) -> i32 { self.u as i32 }
    pub fn target(&self) -> i32 { (self.u >> 32) as i32 }
    pub fn ptr<T>(&self) -> *mut T { self.u as usize as *mut T }
}

#[repr(C)]
pub struct Class {
    pub name: *const c_char,
    pub sup: *mut Class,
    pub supers: [*mut Class; 8],
    /// Class or interface that objects of this class were last converted to, successfully: compiled code looks here.
    pub seen: *mut Class,
    pub depth: c_int,
    pub flags: u16,
    pub state: u8,
    pub kind: u8, // 0: no references inside, 1: object, 2: array of references
    pub etype: u8,
    pub eshift: u8,
    pub elem: *mut Class,
    pub arr: *mut Class,
    pub cp: *mut Cp,
    pub ifs: *mut *mut Class,
    pub nifs: c_int,
    pub allif: *mut *mut Class,
    pub nall: c_int,
    pub fields: *mut Field,
    pub nf: c_int,
    pub methods: *mut Method,
    pub nm: c_int,
    pub vt: *mut *mut Method,
    pub nvt: c_int,
    pub isize: u32,
    pub refs: *mut u32,
    pub nrefs: c_int,
    pub initby: *mut Thread,
    pub mirror: *mut Obj,
    pub src: *const c_char,
    pub bsm: *const u8,
    pub nbsm: c_int,
}

/// Slice over a (pointer, count) pair of a C-layout struct.
pub unsafe fn slice<'a, T>(p: *mut T, n: c_int) -> &'a mut [T] {
    if n <= 0 { &mut [] } else { std::slice::from_raw_parts_mut(p, n as usize) }
}
impl Class {
    pub unsafe fn fields<'a>(this: *mut Class) -> &'a mut [Field] { slice((*this).fields, (*this).nf) }
    pub unsafe fn methods<'a>(this: *mut Class) -> &'a mut [Method] { slice((*this).methods, (*this).nm) }
    /// Every interface implemented, inherited ones included.
    pub unsafe fn interfaces<'a>(this: *mut Class) -> &'a mut [*mut Class] { slice((*this).allif, (*this).nall) }
}

pub const C_RUNNING: u8 = 1;
pub const C_DONE: u8 = 2;
pub const C_ERROR: u8 = 3;
pub const ACC_PRIVATE: u16 = 2;
pub const ACC_STATIC: u16 = 8;
pub const ACC_FINAL: u16 = 16;
pub const ACC_SYNC: u16 = 32;
pub const ACC_VOLATILE: u16 = 64;
pub const ACC_NATIVE: u16 = 256;
pub const ACC_INTERFACE: u16 = 512;
pub const ACC_ABSTRACT: u16 = 1024;

pub const T_RUN: u8 = 0;
pub const T_BLOCKED: u8 = 1;
pub const T_WAITING: u8 = 2;
pub const T_RELOCK: u8 = 3;
pub const T_SLEEP: u8 = 4;
pub const T_DEAD: u8 = 5;

#[repr(C)]
pub struct Thread {
    pub next: *mut Thread,
    pub obj: *mut Obj,
    pub exc: *mut Obj,
    pub wobj: *mut Obj,
    pub stack: *mut Val,
    pub limit: *mut Val,
    pub r: *mut Val,
    pub id: u32,
    pub cnt: u32,
    pub wake: i64,
    pub state: u8,
    pub intr: u8,
    pub daemon: u8,
    /// On a carrier now.
    pub running: bool,
    /// How much input its last call to `inflate0` read.
    pub inflated: i32,
}

/// Slots below the registers of a frame: method, pc, previous frame.
pub const FRAME_HEADER: usize = 3;
pub unsafe fn set_frame(r: *mut Val, m: *mut Method, prev: *mut Val) { *(r.sub(3) as *mut *mut Method) = m; *(r.sub(1) as *mut *mut Val) = prev; }
pub unsafe fn set_frame_pc(r: *mut Val, pc: *mut Ins) { *(r.sub(2) as *mut *mut Ins) = pc; }
pub unsafe fn frame_method(r: *mut Val) -> *mut Method { *(r.sub(3) as *mut *mut Method) }
pub unsafe fn frame_pc(r: *mut Val) -> *mut Ins { *(r.sub(2) as *mut *mut Ins) }
pub unsafe fn frame_prev(r: *mut Val) -> *mut Val { *(r.sub(1) as *mut *mut Val) }

/// Current free run of a size class: `cur..end` is zeroed memory, `bend` ends the block.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Run {
    pub cur: *mut u8,
    pub end: *mut u8,
    /// Cells up to here are free too, but not zeroed yet.
    pub free: *mut u8,
    pub bend: *mut u8,
}
pub const NSC: usize = 64;

#[repr(C)]
#[allow(clippy::upper_case_acronyms)]
pub struct VM {
    pub limit: *mut Val,
    pub r: *mut Val,
    pub pc: *mut Ins,
    pub ret: Val,
    pub sp: *mut c_void,
    pub jsp: *mut c_void,
    pub depth: c_int,
    pub budget: i32,
    pub epoch: u32,
    pub run: [Run; NSC],
    pub exc: *mut Obj,
    pub outer: *mut Method,
    pub cur: *mut Thread,
    /// Owner bits of the current thread in object headers: read by JIT code.
    pub me: u32,
    /// Copy of `cores::multi()` for JIT code.
    pub multi: bool,
    pub resched: u8,
    /// Short time slices since the last turn of the scheduler.
    pub checks: u8,
    /// The VM lock, and how many times it is held.
    pub held: u32,
    pub guard: Option<std::sync::MutexGuard<'static, ()>>,
    /// Bytes given to threads and not counted yet in `heap::allocated`.
    pub allocated: u64,
    /// Recent results of interface method lookup.
    pub recent: [Recent; RECENT],
    /// Text being assembled by a string concatenation.
    pub buffer: Vec<u16>,
    pub jit: c_int,
    pub trace: c_int,
    pub object: *mut Class,
    pub string: *mut Class,
    pub chars: *mut Class,
    pub class_c: *mut Class,
    pub thread: *mut Class,
    pub throwable: *mut Class,
    pub oval: u32,
    pub omsg: u32,
    pub otrace: u32,
    pub otptr: u32,
    pub ocptr: u32,
}

pub const RECENT: usize = 256;
#[derive(Clone, Copy)]
pub struct Recent { pub k: *mut Class, pub im: *mut Method, pub m: *mut Method }

impl VM {
    const EMPTY: VM = VM {
        limit: null_mut(), r: null_mut(), pc: null_mut(), ret: Val::ZERO, sp: null_mut(), jsp: null_mut(),
        depth: 0, budget: 0, epoch: 0,
        run: [Run { cur: null_mut(), end: null_mut(), free: null_mut(), bend: null_mut() }; NSC],
        exc: null_mut(), outer: null_mut(), cur: null_mut(), me: 0, multi: false, resched: 0, checks: 0,
        held: 0, guard: None, allocated: 0, recent: [Recent { k: null_mut(), im: null_mut(), m: null_mut() }; RECENT], buffer: Vec::new(), jit: 0, trace: 0,
        object: null_mut(), string: null_mut(), chars: null_mut(), class_c: null_mut(), thread: null_mut(), throwable: null_mut(),
        oval: 0, omsg: 0, otrace: 0, otptr: 0, ocptr: 0,
    };
    /// State of another carrier: same settings and well-known classes, nothing running.
    pub fn for_carrier(v: &VM) -> VM {
        VM {
            multi: true, epoch: v.epoch, jit: v.jit, trace: v.trace, object: v.object, string: v.string, chars: v.chars, class_c: v.class_c,
            thread: v.thread, throwable: v.throwable, oval: v.oval, omsg: v.omsg, otrace: v.otrace, otptr: v.otptr, ocptr: v.ocptr,
            ..VM::EMPTY
        }
    }
}
static mut FIRST: VM = VM::EMPTY;

/// State of the current carrier (see `cores`).
#[cfg(unix)]
#[inline(always)]
pub fn context() -> *mut VM { CONTEXT.get() }
#[cfg(unix)]
thread_local! { static CONTEXT: std::cell::Cell<*mut VM> = const { std::cell::Cell::new(&raw mut FIRST) }; }
#[cfg(unix)]
pub fn set_context(v: *mut VM) { CONTEXT.set(v); }
#[cfg(target_family = "wasm")]
#[inline(always)]
pub fn context() -> *mut VM { &raw mut FIRST }

/// `vm.field` is a field of the current carrier's state.
#[allow(non_upper_case_globals)]
pub const vm: Current = Current;
pub struct Current;
impl std::ops::Deref for Current {
    type Target = VM;
    #[inline(always)]
    fn deref(&self) -> &VM { unsafe { &*context() } }
}
impl std::ops::DerefMut for Current {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut VM { unsafe { &mut *context() } }
}

/// Module-private global state, only used with the VM lock held (see `cores`), or before threads exist.
pub struct Global<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}
impl<T> Global<T> {
    pub const fn new(v: T) -> Self { Global(UnsafeCell::new(v)) }
    /// Safety: no two references obtained here may be live at the same time.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self) -> &mut T { &mut *self.0.get() }
}

/// Entry points of methods that are not compiled, and of native methods. Set by the JIT.
#[allow(non_upper_case_globals)]
pub static mut jstub_enter: *mut u8 = null_mut();
#[allow(non_upper_case_globals)]
pub static mut jstub_native: *mut u8 = null_mut();

/// Bytes of a C string that lives as long as the VM (symbols do).
pub unsafe fn bytes(p: *const c_char) -> &'static [u8] { CStr::from_ptr(p).to_bytes() }
pub unsafe fn text(p: *const c_char) -> std::borrow::Cow<'static, str> { String::from_utf8_lossy(bytes(p)) }

/// Kind of value a descriptor starts with ('A' for any reference) and the rest of the descriptor.
pub fn desc_type(d: &[u8]) -> (u8, &[u8]) {
    let mut i = 0;
    while d[i] == b'[' { i += 1; }
    if d[i] == b'L' { while d[i] != b';' { i += 1; } }
    (if matches!(d[0], b'[' | b'L') { b'A' } else { d[0] }, &d[i + 1..])
}
/// Index of a type in access-size tables: byte, char, short, int, long, float, double, reference.
pub fn type_index(t: u8) -> usize {
    match t { b'Z' | b'B' => 0, b'C' => 1, b'S' => 2, b'I' => 3, b'J' => 4, b'F' => 5, b'D' => 6, _ => 7 }
}
pub fn type_size(t: u8) -> u32 { [1, 2, 2, 4, 8, 4, 8, size_of::<usize>() as u32][type_index(t)] }
