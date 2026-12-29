//! Data structures shared with the C parts and with JIT-compiled code.
//! Layouts must match `src/jvm.h` exactly: the JIT hard-codes field offsets.
#![allow(dead_code)]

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
    pub unsafe fn owner(this: *mut Obj) -> u32 { (*this).lw >> 20 }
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
    pub fn imm(&self) -> i32 { self.u as i32 }
    pub fn target(&self) -> i32 { (self.u >> 32) as i32 }
    pub fn ptr<T>(&self) -> *mut T { self.u as usize as *mut T }
}

#[repr(C)]
pub struct Class {
    pub name: *const c_char,
    pub sup: *mut Class,
    pub supers: [*mut Class; 8],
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
    pub threads: *mut Thread,
    pub resched: u8,
    pub gcbytes: u64,
    pub gclimit: u64,
    pub gcs: c_int,
    pub nthreads: u32,
    pub jit: c_int,
    pub trace: c_int,
    pub object: *mut Class,
    pub string: *mut Class,
    pub class_c: *mut Class,
    pub thread: *mut Class,
    pub throwable: *mut Class,
    pub oval: u32,
    pub omsg: u32,
    pub otrace: u32,
    pub otptr: u32,
    pub ocptr: u32,
}

/// The VM state. Java threads are green: a single OS thread ever touches it.
#[no_mangle]
#[allow(non_upper_case_globals)]
pub static mut vm: VM = VM {
    limit: null_mut(), r: null_mut(), pc: null_mut(), ret: Val::ZERO, sp: null_mut(), jsp: null_mut(),
    depth: 0, budget: 0, epoch: 0,
    run: [Run { cur: null_mut(), end: null_mut(), bend: null_mut() }; NSC],
    exc: null_mut(), outer: null_mut(), cur: null_mut(), threads: null_mut(), resched: 0,
    gcbytes: 0, gclimit: 0, gcs: 0, nthreads: 0, jit: 0, trace: 0,
    object: null_mut(), string: null_mut(), class_c: null_mut(), thread: null_mut(), throwable: null_mut(),
    oval: 0, omsg: 0, otrace: 0, otptr: 0, ocptr: 0,
};

/// Module-private global state, single-threaded like the VM itself.
pub struct Global<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}
impl<T> Global<T> {
    pub const fn new(v: T) -> Self { Global(UnsafeCell::new(v)) }
    /// Safety: no two references obtained here may be live at the same time.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self) -> &mut T { &mut *self.0.get() }
}

/// Entry points of methods that are not compiled, and of native methods. Set by the JIT.
#[no_mangle]
#[allow(non_upper_case_globals)]
pub static mut jstub_enter: *mut u8 = null_mut();
#[no_mangle]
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
