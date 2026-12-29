//! WebAssembly compiler: a hot method becomes a module with one function, `f(frame, entry) -> code`,
//! which the page instantiates and adds to the function table of the VM.
//!
//! Same rules as on x86-64: everything lives in the Java frame across calls, and compiled code can
//! return to the interpreter at any instruction. WebAssembly cannot unwind its stack, so an exit is
//! a return code other than `EXIT_RETURNED`, which every compiled caller passes on.

use crate::class::icfind;
use crate::heap::sizeclass;
use crate::interp::slowop;
use crate::ir::{table_targets, Ir};
use crate::native::Concat;
use crate::op::Op;
use crate::translate::{op_of, signature, Pool, NOREG};
use crate::vm::*;
use std::mem::offset_of;
use std::ptr::null_mut;
use wasm_encoder::{
    BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, InstructionSink, MemArg, MemoryType, Module,
    RefType, TableType, TypeSection, ValType,
};

pub const EXIT_INTERPRET: i32 = 0;
pub const EXIT_ENTER: i32 = 1;
pub const EXIT_RETURNED: i32 = 2;
pub const EXIT_NATIVE: i32 = 3;

/// Loop iterations between two looks at the clock.
const TICK: i32 = 20_000;
/// Compiled calls inside each other. The stack of a browser is short: deeper ones are interpreted.
const MAX_CALLS: i32 = 1000;
/// Ways into a method, besides its start.
const MAX_ENTRIES: usize = 40;

#[link(wasm_import_module = "env")]
extern "C" {
    /// Instantiates a module. Returns its index in the function table, or 0.
    fn jit(module: *const u8, len: usize) -> u32;
}

// ---- Called by compiled code. A non-zero result means: exit at this instruction.

#[no_mangle]
pub unsafe extern "C" fn jslow(r: *mut Val, pc: *mut Ins) -> i32 {
    let allocates = matches!(op_of(&*pc), Op::NEW | Op::NEWARR | Op::CONCAT | Op::MKLAM | Op::MULTI);
    if allocates && vm.gcbytes > vm.gclimit { return 1; } // the interpreter will collect
    set_frame_pc(r, pc);
    vm.r = r;
    // The interpreter runs the instruction again, and throws the exception itself.
    if slowop(r, pc) != 0 { vm.exc = null_mut(); return 1; }
    0
}
#[no_mangle]
pub unsafe extern "C" fn jmiss(r: *mut Val, pc: *mut Ins) -> i32 {
    let receiver = (*r.add(*(pc.add(1) as *const u16) as usize)).a;
    let m = icfind((*pc).ptr(), (*receiver).cls);
    vm.ret.p = m.cast();
    m.is_null() as i32
}
/// Time to run another thread, or to give the page its turn?
#[no_mangle]
pub unsafe extern "C" fn jtick() -> i32 {
    let stop = crate::interp::should_yield();
    vm.budget = if stop { 0 } else { crate::interp::TIME_SLICE };
    stop as i32
}
unsafe extern "C" fn enter_interpreter(r: *mut Val, _: i32) -> i32 { vm.r = r; EXIT_ENTER }
unsafe extern "C" fn call_native(r: *mut Val, _: i32) -> i32 {
    let Some(native) = (*frame_method(r)).func else { unreachable!() };
    vm.r = frame_prev(r);
    vm.ret = native(r);
    if !vm.exc.is_null() || vm.resched != 0 { EXIT_NATIVE } else { EXIT_RETURNED }
}

pub unsafe fn init() -> bool {
    jstub_enter = enter_interpreter as *const () as *mut u8;
    jstub_native = call_native as *const () as *mut u8;
    true
}
/// Code to call for an entry of `jmap`, which holds the number of the entry plus one.
pub unsafe fn entry(m: *mut Method, offset: u32) -> (*mut u8, u32) { ((*m).jcode, offset - 1) }
pub unsafe fn enter(code: *mut u8, entry: u32, r: *mut Val) -> i32 {
    // SAFETY: on this target, function pointers are indices in the table `jit` adds to.
    let f = std::mem::transmute::<*mut u8, extern "C" fn(*mut Val, i32) -> i32>(code);
    vm.depth = 0;
    let caller = frame_prev(r);
    let result = f(r, entry as i32);
    if result == EXIT_RETURNED { vm.r = caller; }
    result
}

// ---- Typed registers. A virtual register may hold an int here and a long there: each use as another
// type is another WebAssembly local.

/// Type of a local. References are ints: this is wasm32.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { I, J, F, D }
use Kind::{D, F, I, J};
const KINDS: [Kind; 4] = [I, J, F, D];
impl Kind {
    fn of(letter: u8) -> Kind { match letter { b'J' => J, b'F' => F, b'D' => D, _ => I } }
    fn wasm(self) -> ValType { [ValType::I32, ValType::I64, ValType::F32, ValType::F64][self as usize] }
}
/// Type in a register of each element type, in the order of `type_index`.
const ELEMENT_KINDS: [Kind; 8] = [I, I, I, I, J, F, D, I];
/// Result and operand of the conversions from I2L on.
const CONVERSIONS: [(Kind, Kind); 15] =
    [(J, I), (F, I), (D, I), (I, J), (F, J), (D, J), (I, F), (J, F), (D, F), (I, D), (J, D), (F, D), (I, I), (I, I), (I, I)];

/// Types of parameters, with None for the second half of long and double.
fn parameter_kinds(has_receiver: bool, letters: &[u8]) -> Vec<Option<Kind>> {
    let mut kinds = if has_receiver { vec![Some(I)] } else { vec![] };
    for &t in letters {
        kinds.push(Some(Kind::of(t)));
        if matches!(t, b'J' | b'D') { kinds.push(None); }
    }
    kinds
}
/// Method called by a resolved call, or its declaration if there are several.
unsafe fn callee(x: &Ins) -> &Method { if op_of(x) == Op::INVI { &*(*x.ptr::<ICall>()).im } else { &*x.ptr::<Method>() } }

/// Set of typed registers.
type Set = Vec<u64>;
fn has(s: &[u64], k: usize) -> bool { s[k / 64] >> (k % 64) & 1 != 0 }
fn insert(s: &mut [u64], k: usize) { s[k / 64] |= 1 << (k % 64); }
fn remove(s: &mut [u64], k: usize) { s[k / 64] &= !(1 << (k % 64)); }
/// Adds `from` except one member. Says whether that changed anything.
fn unite(s: &mut [u64], from: &[u64], except: Option<usize>) -> bool {
    let mut changed = false;
    for (w, (a, &b)) in s.iter_mut().zip(from).enumerate() {
        let b = match except { Some(k) if k / 64 == w => b & !(1 << (k % 64)), _ => b };
        changed |= b & !*a != 0;
        *a |= b;
    }
    changed
}
fn members(s: &[u64]) -> Vec<usize> { (0..s.len() * 64).filter(|&k| has(s, k)).collect() }

/// Reads and writes of an instruction, as typed registers.
#[derive(Default, Clone)]
struct Effects { uses: Vec<usize>, def: Option<usize> }

// ---- Control flow. WebAssembly only has nested blocks: jumping forward leaves a block, jumping back
// repeats a loop.

/// Covers `start..end`. A block is left towards `end`; a loop is repeated from `start`.
#[derive(Clone, Copy)]
struct Scope { start: isize, end: isize, is_loop: bool }

struct Scopes(Vec<Scope>);
impl Scopes {
    fn add(&mut self, start: isize, end: isize, is_loop: bool) {
        for s in &mut self.0 {
            if s.is_loop != is_loop { continue; }
            if is_loop && s.start == start { s.end = s.end.max(end); return; }
            if !is_loop && s.end == end { s.start = s.start.min(start); return; }
        }
        self.0.push(Scope { start, end, is_loop });
    }
    /// Stretches overlapping scopes until they nest. Returns false for a loop with several ways in.
    fn nest(&mut self) -> bool {
        let n = self.0.len();
        for _ in 0..200 {
            let mut changed = false;
            for i in 0..n {
                for j in 0..n {
                    let (a, b) = (self.0[i], self.0[j]);
                    if !(a.start < b.start && b.start < a.end && a.end < b.end) { continue; }
                    match (a.is_loop, b.is_loop) {
                        (false, true) => return false,
                        (true, true) => self.0[i].end = b.end,
                        (_, false) => self.0[j].start = a.start,
                    }
                    changed = true;
                }
            }
            if !changed {
                let jumps_inside = |block: &Scope, l: &Scope| !block.is_loop && l.is_loop && block.start < l.start && l.start < block.end && block.end < l.end;
                return !self.0.iter().any(|a| self.0.iter().any(|b| jumps_inside(a, b)));
            }
        }
        false
    }
}

// ---- Compilation of one method

// Locals: the two parameters, then
const FRAME: u32 = 0;
const ENTRY: u32 = 1;
/// Address of the header of the outermost frame: offsets cannot be negative.
const BASE: u32 = 2;
/// Iterations left before the next tick.
const COUNTDOWN: u32 = 3;
const TEMP: u32 = 4;
const TEMP2: u32 = 5;
const FIRST_REGISTER: u32 = 6;

// Functions of the module, imports first.
const SLOW: u32 = 0;
const MISS: u32 = 1;
const TICK_FUNCTION: u32 = 2;
const ITSELF: u32 = 3;

const HEADER: u32 = 8 * FRAME_HEADER as u32;
const POINTER: u32 = size_of::<usize>() as u32;

struct Compiler {
    ir: Ir,
    f: Function,
    /// Typed registers of each virtual register, and back.
    ids: Vec<[Option<usize>; 4]>,
    typed: Vec<(usize, Kind)>,
    effects: Vec<Effects>,
    /// Local variable of each typed register.
    locals: Vec<u32>,
    live_in: Vec<Set>,
    live_out: Vec<Set>,
    /// Typed registers that are ever written: the others never need saving.
    written: Set,
    /// Virtual registers known not to be null here.
    non_null: Vec<bool>,
    scopes: Vec<Scope>,
    /// Open scopes, and number of open blocks, `if` included.
    open: Vec<usize>,
    depth: u32,
    /// Some jump could not be expressed.
    failed: bool,
}

fn at(offset: u32, align: u32) -> MemArg { MemArg { offset: offset as u64, align, target: Default::default(), ordering: None } }
/// Address of a VM global, for absolute accesses.
#[allow(unused_unsafe)]
macro_rules! global { ($($f:tt)*) => { unsafe { &raw const $($f)* as u32 } }; }

impl Compiler {
    fn code(&mut self) -> InstructionSink<'_> { self.f.instructions() }

    // ---- Types
    fn id(&mut self, v: usize, k: Kind) -> usize {
        let typed = &mut self.typed;
        *self.ids[v][k as usize].get_or_insert_with(|| { typed.push((v, k)); typed.len() - 1 })
    }
    unsafe fn pool(&self, i: usize) -> Pool { Pool((*(*self.ir.bodies[self.ir.body[i] as usize].method).cls).cp) }
    /// Types of operands a, b and c.
    unsafe fn kinds(&self, i: usize) -> [Kind; 3] {
        let x = &self.ir.ins[i];
        let op = self.ir.op(i);
        let within = |first, last| op.within(first, last);
        match op {
            Op::MOV | Op::LDC | Op::GETS | Op::PUTS | Op::RPUTS => { let k = Kind::of(x.c as u8); [k, k, I] }
            Op::LNEG => [J, J, I],
            Op::FNEG => [F, F, I],
            Op::DNEG | Op::DSQRT => [D, D, I],
            Op::LCMP => [I, J, J],
            Op::FCMPL | Op::FCMPG => [I, F, F],
            Op::DCMPL | Op::DCMPG => [I, D, D],
            Op::RETV => [Kind::of((*self.ir.bodies[0].method).ret as u8), I, I],
            Op::RPUTF => [Kind::of(desc_type(bytes(self.pool(i).member(x.imm() as usize).1)).0), I, I],
            _ if within(Op::LSHL, Op::LUSHR).is_some() => [J, J, I],
            _ if within(Op::LADD, Op::LXOR).is_some() => [J, J, J],
            _ if within(Op::LADDI, Op::LXORI).is_some() => [J, J, I],
            _ if within(Op::FADD, Op::FREM).is_some() => [F; 3],
            _ if within(Op::DADD, Op::DREM).is_some() => [D; 3],
            _ if within(Op::LJEQ, Op::LJLEI).is_some() => [J, J, I],
            _ if within(Op::FJLT, Op::FJNE).is_some() => [F, F, I],
            _ if within(Op::DJLT, Op::DJNE).is_some() => [D, D, I],
            _ if within(Op::INVS, Op::INVI).is_some() => [Kind::of(callee(x).ret as u8), I, I],
            _ => {
                if let Some(n) = within(Op::I2L, Op::I2S) { let (to, from) = CONVERSIONS[n]; return [to, from, I]; }
                let families = [(Op::ALD_B, Op::ALD_A), (Op::AST_B, Op::AST_A), (Op::GETF_B, Op::GETF_A), (Op::PUTF_B, Op::PUTF_A)];
                let n = families.into_iter().find_map(|(first, last)| within(first, last));
                [n.map_or(I, |n| ELEMENT_KINDS[n]), I, I]
            }
        }
    }
    unsafe fn arg_kinds(&self, i: usize) -> Vec<Option<Kind>> {
        let x = &self.ir.ins[i];
        let instance = |m: &Method| m.flags & ACC_STATIC == 0;
        let (receiver, letters) = match self.ir.op(i) {
            Op::MULTI | Op::RMULTI => return vec![Some(I); x.b as usize],
            Op::INVS | Op::INVSP | Op::INVV | Op::INVI | Op::INVSC => { let m = callee(x); (instance(m), signature(bytes(m.desc)).0) }
            op @ (Op::RINV | Op::RINDY) => (op == Op::RINV && x.target() != 184, signature(bytes(self.pool(i).member(x.imm() as usize).1)).0),
            Op::CONCAT => (false, signature(bytes((*x.ptr::<Concat>()).desc)).0),
            Op::MKLAM => (false, Class::fields(x.ptr()).iter().map(|f| bytes(f.desc)[0]).collect()),
            op => unreachable!("arguments of {op:?}"),
        };
        parameter_kinds(receiver, &letters)
    }
    unsafe fn find_effects(&mut self, i: usize) -> Effects {
        let kinds = self.kinds(i);
        let x = self.ir.ins[i];
        let op = self.ir.op(i);
        let mut e = Effects::default();
        for ((r, kind), format) in [x.a, x.b, x.c].into_iter().zip(kinds).zip(op.format()) {
            match format {
                b'd' if r != NOREG => e.def = Some(self.id(r as usize, kind)),
                b'u' => { let id = self.id(r as usize, kind); e.uses.push(id); }
                _ => {}
            }
        }
        if op.has_args() {
            let args = self.ir.args(i).to_vec();
            for (r, kind) in args.into_iter().zip(self.arg_kinds(i)) {
                if let Some(kind) = kind { let id = self.id(r as usize, kind); e.uses.push(id); }
            }
        }
        // They lock `this`, or the class.
        if matches!(op, Op::SYNCIN | Op::SYNCOUT) && (*self.ir.bodies[0].method).flags & ACC_STATIC == 0 { let id = self.id(0, I); e.uses.push(id); }
        e
    }

    // ---- Liveness
    /// Where exceptions thrown by an instruction are handled.
    unsafe fn handlers(&self, i: usize) -> Vec<usize> {
        let m = &*self.ir.bodies[0].method;
        let (mut origin, mut body) = (self.ir.origin[i], self.ir.body[i] as usize);
        while body != 0 { (origin, body) = (self.ir.bodies[body].call, self.ir.bodies[body].caller); }
        let pc = *m.bpc.add(origin.offset_from(m.ins) as usize);
        let around = slice(m.ex, m.nex).iter().enumerate().filter(|(_, e)| pc >= e.start && pc < e.end);
        around.map(|(h, _)| self.ir.map[*m.ht.add(h) as usize]).collect()
    }
    unsafe fn find_live(&mut self, starts: &[usize]) {
        let m = &*self.ir.bodies[0].method;
        let caught = (m.nex != 0).then(|| self.id(m.excreg as usize, I));
        let words = self.typed.len().div_ceil(64).max(1);
        let n = self.ir.ins.len();
        self.live_in = vec![vec![0; words]; n + 1];
        self.live_out = self.live_in.clone();
        self.written = vec![0; words];
        for d in self.effects.iter().filter_map(|e| e.def).chain(caught) { insert(&mut self.written, d); }
        let handlers: Vec<Vec<usize>> = starts.iter().map(|&i| if m.nex != 0 { self.handlers(i) } else { vec![] }).collect();
        loop {
            let mut changed = false;
            for (&i, handlers) in starts.iter().zip(&handlers).rev() {
                let mut s = std::mem::take(&mut self.live_out[i]);
                if self.ir.op(i).falls_through() { unite(&mut s, &self.live_in[self.ir.next(i)], None); }
                self.ir.for_each_target(i, |t| { unite(&mut s, &self.live_in[t], None); });
                self.live_out[i].clone_from(&s);
                let e = &self.effects[i];
                // Writing a register as one type ends its life as any other.
                if let Some(d) = e.def { for k in self.ids[self.typed[d].0].into_iter().flatten() { remove(&mut s, k); } }
                for &u in &e.uses { insert(&mut s, u); }
                for &h in handlers { unite(&mut s, &self.live_in[h], caught); }
                changed |= unite(&mut self.live_in[i], &s, None);
            }
            if !changed { break; }
        }
    }

    // ---- Pieces of code
    fn close(&mut self) { self.code().end(); self.depth -= 1; }
    fn open_if(&mut self, t: BlockType) { self.code().if_(t); self.depth += 1; }
    fn otherwise(&mut self) { self.code().else_(); }
    fn constant(&mut self, k: Kind, v: i64) { match k { J => self.code().i64_const(v), _ => self.code().i32_const(v as i32) }; }
    /// Loads from the address on the stack.
    fn load(&mut self, k: Kind, offset: u32) {
        let mut c = self.code();
        match k { I => c.i32_load(at(offset, 2)), J => c.i64_load(at(offset, 3)), F => c.f32_load(at(offset, 2)), D => c.f64_load(at(offset, 3)) };
    }
    fn store(&mut self, k: Kind, offset: u32) {
        let mut c = self.code();
        match k { I => c.i32_store(at(offset, 2)), J => c.i64_store(at(offset, 3)), F => c.f32_store(at(offset, 2)), D => c.f64_store(at(offset, 3)) };
    }
    /// Loads a 32-bit global of the VM.
    fn load_global(&mut self, address: u32) { self.code().i32_const(0); self.load(I, address); }
    fn store_global(&mut self, address: u32, v: u32) { self.code().i32_const(0).i32_const(v as i32); self.store(I, address); }

    fn slot(&self, v: usize) -> u32 { HEADER + self.ir.home[v] as u32 * 8 }
    fn local(&mut self, v: usize, k: Kind) -> u32 { let id = self.id(v, k); self.locals[id] }
    fn get(&mut self, v: u16, k: Kind) { let l = self.local(v as usize, k); self.code().local_get(l); }
    fn set(&mut self, v: u16, k: Kind) {
        let l = self.local(v as usize, k);
        self.code().local_set(l);
        self.non_null[v as usize] = false;
    }
    /// Writes locals to their home in the frame.
    fn spill(&mut self, s: &[u64]) {
        for k in members(s) {
            if !has(&self.written, k) { continue; }
            let (v, kind) = self.typed[k];
            let l = self.locals[k];
            self.code().local_get(BASE).local_get(l);
            self.store(kind, self.slot(v));
        }
    }
    fn reload(&mut self, s: &[u64]) {
        for k in members(s) {
            let (v, kind) = self.typed[k];
            let l = self.locals[k];
            self.code().local_get(BASE);
            self.load(kind, self.slot(v));
            self.code().local_set(l);
        }
    }

    // ---- Leaving compiled code
    fn body_offset(&self, body: usize) -> u32 { self.ir.bodies[body].base as u32 * 8 }
    /// Pushes the address of the frame of a body.
    fn frame_address(&mut self, body: usize) {
        let offset = self.body_offset(body) as i32;
        self.code().local_get(FRAME);
        if offset != 0 { self.code().i32_const(offset).i32_add(); }
    }
    /// Writes the headers of frames that only exist because of inlining.
    fn write_frames(&mut self, body: usize) {
        if body == 0 { return; }
        let b = &self.ir.bodies[body];
        let (caller, call, method) = (b.caller, b.call as i32, b.method as i32);
        let (frame, caller_frame) = (HEADER + self.body_offset(body), HEADER + self.body_offset(caller));
        self.write_frames(caller);
        self.code().local_get(BASE).i32_const(call);
        self.store(I, caller_frame - 16);
        self.code().local_get(BASE).i32_const(method);
        self.store(I, frame - 24);
        self.code().local_get(BASE);
        self.frame_address(caller);
        self.store(I, frame - 8);
    }
    /// Returns to the interpreter. Registers and frames are saved already.
    fn leave(&mut self, i: usize) {
        let body = self.ir.body[i] as usize;
        if body != 0 { self.store_global(global!(vm.outer), self.ir.bodies[0].method as u32); }
        self.code().i32_const(0);
        self.frame_address(body);
        self.store(I, global!(vm.r));
        self.store_global(global!(vm.pc), self.ir.origin[i] as u32);
        self.code().i32_const(EXIT_INTERPRET).return_();
    }
    fn exit(&mut self, i: usize) {
        self.save_all(i);
        self.leave(i);
    }
    fn save_all(&mut self, i: usize) {
        let live = std::mem::take(&mut self.live_in[i]);
        self.spill(&live);
        self.live_in[i] = live;
        self.write_frames(self.ir.body[i] as usize);
    }
    /// Exits if the condition on the stack holds.
    fn exit_if(&mut self, i: usize) {
        self.open_if(BlockType::Empty);
        self.exit(i);
        self.close();
    }
    /// Calls the runtime for an instruction.
    fn call_runtime(&mut self, function: u32, i: usize) {
        self.frame_address(self.ir.body[i] as usize);
        let pc = self.ir.origin[i] as i32;
        self.code().i32_const(pc).call(function);
        self.open_if(BlockType::Empty);
        self.leave(i);
        self.close();
    }
    unsafe fn slow(&mut self, i: usize) {
        self.save_all(i);
        self.call_runtime(SLOW, i);
        if let Some(d) = self.effects[i].def {
            let (v, kind) = self.typed[d];
            self.code().local_get(BASE);
            self.load(kind, self.slot(v));
            self.set(v as u16, kind);
        }
    }
    fn null_check(&mut self, v: u16, i: usize) {
        if self.non_null[v as usize] { return; }
        self.get(v, I);
        self.code().i32_eqz();
        self.exit_if(i);
        self.non_null[v as usize] = true;
    }

    // ---- Jumps
    /// How many blocks a branch from `i` to `to` leaves.
    fn label(&mut self, i: isize, to: usize) -> u32 {
        let to = to as isize;
        let backwards = to <= i;
        let scopes = &self.scopes;
        let found = self.open.iter().rposition(|&s| { let s = scopes[s]; s.is_loop == backwards && if backwards { s.start == to } else { s.end == to } });
        match found { Some(k) => self.depth - 1 - k as u32, None => { self.failed = true; 0 } }
    }
    fn goto(&mut self, i: isize, to: usize) { let l = self.label(i, to); self.code().br(l); }
    fn goto_if(&mut self, i: usize, to: usize) { let l = self.label(i as isize, to); self.code().br_if(l); }

    /// Pushes the condition of a jump.
    fn condition(&mut self, x: &Ins) {
        let op = op_of(x);
        let within = |first, last| op.within(first, last);
        let int = |c: &mut InstructionSink, n: usize| { match n { 0 => c.i32_eq(), 1 => c.i32_ne(), 2 => c.i32_lt_s(), 3 => c.i32_ge_s(), 4 => c.i32_gt_s(), _ => c.i32_le_s() }; };
        let long = |c: &mut InstructionSink, n: usize| { match n { 0 => c.i64_eq(), 1 => c.i64_ne(), 2 => c.i64_lt_s(), 3 => c.i64_ge_s(), 4 => c.i64_gt_s(), _ => c.i64_le_s() }; };
        if let Some(n) = within(Op::IJEQ, Op::IJLE) { self.get(x.a, I); self.get(x.b, I); int(&mut self.code(), n); }
        else if let Some(n) = within(Op::IJEQI, Op::IJLEI) { self.get(x.a, I); self.constant(I, x.imm() as i64); int(&mut self.code(), n); }
        else if let Some(n) = within(Op::LJEQ, Op::LJLE) { self.get(x.a, J); self.get(x.b, J); long(&mut self.code(), n); }
        else if let Some(n) = within(Op::LJEQI, Op::LJLEI) { self.get(x.a, J); self.constant(J, x.imm() as i64); long(&mut self.code(), n); }
        else if let Some((k, n)) = within(Op::FJLT, Op::FJNE).map(|n| (F, n)).or(within(Op::DJLT, Op::DJNE).map(|n| (D, n))) {
            // < !< <= !<= == !=
            self.get(x.a, k);
            self.get(x.b, k);
            let mut c = self.code();
            match (k, n / 2) { (F, 0) => c.f32_lt(), (F, 1) => c.f32_le(), (F, _) => c.f32_eq(), (_, 0) => c.f64_lt(), (_, 1) => c.f64_le(), _ => c.f64_eq() };
            if n % 2 == 1 { c.i32_eqz(); }
        } else {
            self.get(x.a, I);
            if matches!(op, Op::AJEQ | Op::AJNE) { self.get(x.b, I); }
            let mut c = self.code();
            match op { Op::AJEQ => { c.i32_eq(); } Op::AJNE => { c.i32_ne(); } Op::AJNULL => { c.i32_eqz(); } _ => {} }
        }
    }

    // ---- Calls
    unsafe fn call(&mut self, x: &Ins, i: usize) {
        let op = self.ir.op(i);
        let m = &*self.ir.bodies[0].method;
        let body = self.ir.body[i] as usize;
        let frame = self.body_offset(body);
        let new_frame = self.ir.frame_after(body) as u32 * 8;
        let args = self.ir.args(i).to_vec();
        let kinds = self.arg_kinds(i);
        let ret = callee(x).ret as u8;
        let result = (x.a != NOREG && ret != b'V').then_some((x.a, Kind::of(ret)));
        if op != Op::INVS { self.null_check(args[0], i); }
        // Enough room on both stacks?
        self.code().local_get(FRAME).i32_const(new_frame as i32).i32_add();
        self.load_global(global!(vm.limit));
        self.code().i32_gt_u();
        self.load_global(global!(vm.depth));
        self.code().i32_const(MAX_CALLS).i32_ge_s().i32_or();
        self.exit_if(i);

        self.write_frames(body);
        let mut saved = self.live_out[i].clone();
        if let Some((v, kind)) = result { let id = self.id(v as usize, kind); remove(&mut saved, id); }
        for h in self.handlers(i) { unite(&mut saved, &self.live_in[h], None); }
        // An interface call may exit half way, and then needs everything.
        if op == Op::INVI { unite(&mut saved, &self.live_in[i], None); }
        if m.nex != 0 { if let Some(e) = self.ids[m.excreg as usize][I as usize] { if !has(&self.live_in[i], e) { remove(&mut saved, e); } } }
        self.spill(&saved);
        for (n, (&v, kind)) in args.iter().zip(&kinds).enumerate() {
            let Some(kind) = *kind else { continue };
            self.code().local_get(BASE);
            self.get(v, kind);
            self.store(kind, HEADER + new_frame + n as u32 * 8);
        }

        // Method to call, in TEMP.
        match op {
            Op::INVV => {
                self.get(args[0], I);
                self.load(I, offset_of!(Obj, cls) as u32);
                self.load(I, offset_of!(Class, vt) as u32);
                self.load(I, (*x.ptr::<Method>()).vidx as u32 * POINTER);
                self.code().local_set(TEMP);
            }
            Op::INVI => {
                let site: *mut ICall = x.ptr();
                let seen = (*site).n.clamp(1, 4) as usize;
                self.code().i32_const(0).local_set(TEMP);
                self.get(args[0], I);
                self.load(I, offset_of!(Obj, cls) as u32);
                self.code().local_set(TEMP2);
                for n in 0..seen {
                    if n > 0 { self.otherwise(); }
                    self.code().local_get(TEMP2);
                    self.load_global(global!((*site).e[n].k));
                    self.code().i32_eq();
                    self.open_if(BlockType::Empty);
                    self.load_global(global!((*site).e[n].m));
                    self.code().local_set(TEMP);
                }
                for _ in 0..seen { self.close(); }
                self.code().local_get(TEMP).i32_eqz();
                self.open_if(BlockType::Empty);
                self.call_runtime(MISS, i);
                self.load_global(global!(vm.ret));
                self.code().local_set(TEMP);
                self.close();
            }
            _ => { self.code().i32_const(x.u as i32).local_set(TEMP); }
        }

        // Frame headers
        let pc = self.ir.origin[i] as i32;
        self.code().local_get(BASE).i32_const(pc);
        self.store(I, HEADER + frame - 16);
        self.code().local_get(BASE);
        self.frame_address(body);
        self.store(I, HEADER + new_frame - 8);
        self.code().local_get(BASE).local_get(TEMP);
        self.store(I, HEADER + new_frame - 24);

        self.count_call(true);
        self.code().local_get(FRAME).i32_const(new_frame as i32).i32_add().i32_const(0);
        if op == Op::INVS && std::ptr::eq(x.ptr::<Method>(), m) {
            self.code().call(ITSELF);
        } else {
            self.code().local_get(TEMP);
            self.load(I, offset_of!(Method, jcode) as u32);
            self.code().call_indirect(0, 0);
        }
        self.code().local_tee(TEMP2).i32_const(EXIT_RETURNED).i32_ne();
        self.open_if(BlockType::Empty);
        self.code().local_get(TEMP2).return_();
        self.close();
        self.count_call(false);
        if let Some((v, kind)) = result {
            self.code().i32_const(0);
            self.load(kind, global!(vm.ret));
            self.set(v, kind);
        }
    }
    fn count_call(&mut self, enter: bool) {
        self.code().i32_const(0);
        self.load_global(global!(vm.depth));
        self.code().i32_const(if enter { 1 } else { -1 }).i32_add();
        self.store(I, global!(vm.depth));
    }

    // ---- Arithmetic
    fn divide(&mut self, x: &Ins, k: Kind, remainder: bool, i: usize) {
        let operation = |c: &mut Compiler| {
            let mut c = c.code();
            match (k, remainder) { (J, false) => c.i64_div_s(), (J, true) => c.i64_rem_s(), (_, false) => c.i32_div_s(), _ => c.i32_rem_s() };
        };
        self.get(x.c, k);
        if k == J { self.code().i64_eqz(); } else { self.code().i32_eqz(); }
        self.exit_if(i);
        if remainder {
            self.get(x.b, k);
            self.get(x.c, k);
            operation(self);
        } else {
            // MIN / -1 traps: negate instead.
            self.get(x.c, k);
            self.constant(k, -1);
            if k == J { self.code().i64_eq(); } else { self.code().i32_eq(); }
            self.open_if(BlockType::Result(k.wasm()));
            self.negate(x.b, k);
            self.otherwise();
            self.get(x.b, k);
            self.get(x.c, k);
            operation(self);
            self.close();
        }
        self.set(x.a, k);
    }
    fn divide_imm(&mut self, x: &Ins, k: Kind, remainder: bool) {
        if x.imm() == -1 {
            if remainder { self.constant(k, 0); } else { self.negate(x.b, k); }
        } else {
            self.get(x.b, k);
            self.constant(k, x.imm() as i64);
            let mut c = self.code();
            match (k, remainder) { (J, false) => c.i64_div_s(), (J, true) => c.i64_rem_s(), (_, false) => c.i32_div_s(), _ => c.i32_rem_s() };
        }
        self.set(x.a, k);
    }
    fn negate(&mut self, v: u16, k: Kind) {
        self.constant(k, 0);
        self.get(v, k);
        if k == J { self.code().i64_sub(); } else { self.code().i32_sub(); }
    }
    /// Operation number `n` of the int family (add sub mul div rem shl shr ushr and or xor), but division.
    /// The shift count of a long must be a long already.
    fn integer(&mut self, k: Kind, n: usize) {
        let mut c = self.code();
        if k == J {
            match n { 0 => c.i64_add(), 1 => c.i64_sub(), 2 => c.i64_mul(), 5 => c.i64_shl(), 6 => c.i64_shr_s(), 7 => c.i64_shr_u(), 8 => c.i64_and(), 9 => c.i64_or(), _ => c.i64_xor() };
        } else {
            match n { 0 => c.i32_add(), 1 => c.i32_sub(), 2 => c.i32_mul(), 5 => c.i32_shl(), 6 => c.i32_shr_s(), 7 => c.i32_shr_u(), 8 => c.i32_and(), 9 => c.i32_or(), _ => c.i32_xor() };
        }
    }
    /// -1, 0 or 1 as the difference of two comparisons. NaN counts as less or greater.
    fn compare_fp(&mut self, x: &Ins, k: Kind, nan_is_greater: bool) {
        let test = |c: &mut Compiler, less: bool, or_equal: bool| {
            c.get(x.b, k);
            c.get(x.c, k);
            let mut c = c.code();
            match (k, less, or_equal) {
                (F, true, false) => c.f32_lt(), (F, true, true) => c.f32_le(), (F, false, false) => c.f32_gt(), (F, false, true) => c.f32_ge(),
                (_, true, false) => c.f64_lt(), (_, true, true) => c.f64_le(), (_, false, false) => c.f64_gt(), (_, false, true) => c.f64_ge(),
            };
        };
        if nan_is_greater {
            // 1 - (b <= c) - (b < c)
            self.code().i32_const(1);
            test(self, true, true);
            self.code().i32_sub();
            test(self, true, false);
            self.code().i32_sub();
        } else {
            // (b >= c) + (b > c) - 1
            test(self, false, true);
            test(self, false, false);
            self.code().i32_add().i32_const(1).i32_sub();
        }
        self.set(x.a, I);
    }
    fn convert(&mut self, x: &Ins, n: usize) {
        let (to, from) = CONVERSIONS[n];
        self.get(x.b, from);
        let mut c = self.code();
        // Saturating truncation follows the rules of Java exactly.
        match op_of(x) {
            Op::I2L => c.i64_extend_i32_s(), Op::I2F => c.f32_convert_i32_s(), Op::I2D => c.f64_convert_i32_s(),
            Op::L2I => c.i32_wrap_i64(), Op::L2F => c.f32_convert_i64_s(), Op::L2D => c.f64_convert_i64_s(),
            Op::F2I => c.i32_trunc_sat_f32_s(), Op::F2L => c.i64_trunc_sat_f32_s(), Op::F2D => c.f64_promote_f32(),
            Op::D2I => c.i32_trunc_sat_f64_s(), Op::D2L => c.i64_trunc_sat_f64_s(), Op::D2F => c.f32_demote_f64(),
            Op::I2B => c.i32_extend8_s(), Op::I2C => c.i32_const(0xFFFF).i32_and(), _ => c.i32_extend16_s(),
        };
        self.set(x.a, to);
    }

    // ---- Memory
    /// Loads an element of type `t`, as in `type_index`, from the address on the stack.
    fn load_element(&mut self, t: usize, offset: u32) {
        match t {
            0 => { self.code().i32_load8_s(at(offset, 0)); }
            1 => { self.code().i32_load16_u(at(offset, 1)); }
            2 => { self.code().i32_load16_s(at(offset, 1)); }
            _ => self.load(ELEMENT_KINDS[t], offset),
        }
    }
    fn store_element(&mut self, t: usize, offset: u32) {
        match t {
            0 => { self.code().i32_store8(at(offset, 0)); }
            1 | 2 => { self.code().i32_store16(at(offset, 1)); }
            _ => self.store(ELEMENT_KINDS[t], offset),
        }
    }
    /// Checks an array access, exiting if it fails.
    fn check_index(&mut self, x: &Ins, i: usize) {
        self.null_check(x.b, i);
        self.get(x.c, I);
        self.get(x.b, I);
        self.load(I, offset_of!(Obj, len) as u32);
        self.code().i32_ge_u();
        self.exit_if(i);
    }
    /// Pushes the address of an element, `DATA` bytes too low.
    fn element_address(&mut self, x: &Ins, t: usize) {
        self.get(x.b, I);
        self.get(x.c, I);
        let shift = [0, 1, 1, 2, 3, 2, 3, POINTER.trailing_zeros() as i32][t];
        if shift != 0 { self.code().i32_const(shift).i32_shl(); }
        self.code().i32_add();
    }
    fn class_of(&mut self, v: u16) { self.get(v, I); self.load(I, offset_of!(Obj, cls) as u32); }
    unsafe fn store_reference(&mut self, x: &Ins, i: usize) {
        self.check_index(x, i);
        // Fine without a subclass check: null, the exact class, and Object[].
        self.get(x.a, I);
        self.code().i32_eqz();
        self.open_if(BlockType::Result(ValType::I32));
        self.code().i32_const(1);
        self.otherwise();
        self.class_of(x.b);
        self.load(I, offset_of!(Class, elem) as u32);
        self.code().local_tee(TEMP);
        self.class_of(x.a);
        self.code().i32_eq().local_get(TEMP).i32_const(vm.object as i32).i32_eq().i32_or();
        self.close();
        self.open_if(BlockType::Empty);
        self.element_address(x, 7);
        self.get(x.a, I);
        self.store(I, DATA as u32);
        self.otherwise();
        self.slow(i);
        self.close();
    }
    /// Bump allocation; the runtime takes over when the run is full.
    unsafe fn allocate(&mut self, x: &Ins, i: usize) {
        let k: *mut Class = x.ptr();
        if let Some((class, size)) = sizeclass((*k).isize) {
            self.load_global(global!(vm.run[class].cur));
            self.code().local_tee(TEMP).i32_const(size as i32).i32_add().local_tee(TEMP2);
            self.load_global(global!(vm.run[class].end));
            self.code().i32_le_u();
            self.open_if(BlockType::Empty);
            self.code().i32_const(0).local_get(TEMP2);
            self.store(I, global!(vm.run[class].cur));
            self.code().local_get(TEMP).i32_const(k as i32);
            self.store(I, offset_of!(Obj, cls) as u32);
            self.code().local_get(TEMP);
            self.load_global(global!(vm.epoch));
            self.store(I, offset_of!(Obj, lw) as u32);
            self.code().local_get(TEMP);
            self.set(x.a, I);
            self.otherwise();
            self.slow(i);
            self.close();
        } else {
            self.slow(i);
        }
        self.non_null[x.a as usize] = true;
    }
    unsafe fn check_class(&mut self, x: &Ins, i: usize) {
        let cast = self.ir.op(i) == Op::CAST;
        let v = if cast { x.a } else { x.b };
        let k = &*x.ptr::<Class>();
        let class = x.u as i32;
        if k.flags & ACC_INTERFACE != 0 || !k.elem.is_null() || k.depth > 7 {
            if !cast { return self.slow(i); }
            self.get(v, I);
            self.open_if(BlockType::Empty);
            self.class_of(v);
            self.code().i32_const(class).i32_ne();
            self.open_if(BlockType::Empty);
            self.slow(i);
            self.close();
            self.close();
            return;
        }
        // Each class lists its superclasses by depth.
        self.get(v, I);
        self.open_if(BlockType::Result(ValType::I32));
        self.class_of(v);
        self.load(I, offset_of!(Class, supers) as u32 + POINTER * k.depth as u32);
        self.code().i32_const(class).i32_eq();
        self.otherwise();
        self.code().i32_const(cast as i32);
        self.close();
        if cast { self.code().i32_eqz(); self.exit_if(i); } else { self.set(x.a, I); }
    }

    unsafe fn emit(&mut self, i: usize) {
        let x = &self.ir.ins[i].clone();
        let op = self.ir.op(i);
        let kinds = self.kinds(i);
        let [kind, ..] = kinds;
        let to = i.wrapping_add_signed(x.target() as isize);
        let family = |first, last| op.within(first, last);
        match op {
            Op::NOP => {}
            Op::MOV => if x.a != x.b {
                let known = self.non_null[x.b as usize];
                self.get(x.b, kind);
                self.set(x.a, kind);
                self.non_null[x.a as usize] = known;
            },
            Op::LDC => {
                match kind {
                    F => { self.code().f32_const(f32::from_bits(x.u as u32).into()); }
                    D => { self.code().f64_const(f64::from_bits(x.u).into()); }
                    k => self.constant(k, x.u as i64),
                }
                self.set(x.a, kind);
            }

            Op::IDIV | Op::IREM => self.divide(x, I, op == Op::IREM, i),
            Op::LDIV | Op::LREM => self.divide(x, J, op == Op::LREM, i),
            Op::IDIVI | Op::IREMI => self.divide_imm(x, I, op == Op::IREMI),
            Op::LDIVI | Op::LREMI => self.divide_imm(x, J, op == Op::LREMI),
            _ if let Some((k, n)) = family(Op::IADD, Op::IXOR).map(|n| (I, n)).or(family(Op::LADD, Op::LXOR).map(|n| (J, n))) => {
                self.get(x.b, k);
                self.get(x.c, kinds[2]);
                if k == J && kinds[2] == I { self.code().i64_extend_i32_s(); } // shift count
                self.integer(k, n);
                self.set(x.a, k);
            }
            _ if let Some((k, n)) = family(Op::IADDI, Op::IXORI).map(|n| (I, n)).or(family(Op::LADDI, Op::LXORI).map(|n| (J, n))) => {
                self.get(x.b, k);
                self.constant(k, x.imm() as i64);
                self.integer(k, n);
                self.set(x.a, k);
            }
            Op::FADD | Op::FSUB | Op::FMUL | Op::FDIV | Op::DADD | Op::DSUB | Op::DMUL | Op::DDIV => {
                self.get(x.b, kind);
                self.get(x.c, kind);
                let mut c = self.code();
                match op {
                    Op::FADD => c.f32_add(), Op::FSUB => c.f32_sub(), Op::FMUL => c.f32_mul(), Op::FDIV => c.f32_div(),
                    Op::DADD => c.f64_add(), Op::DSUB => c.f64_sub(), Op::DMUL => c.f64_mul(), _ => c.f64_div(),
                };
                self.set(x.a, kind);
            }
            Op::INEG | Op::LNEG => { self.negate(x.b, kind); self.set(x.a, kind); }
            Op::FNEG | Op::DNEG | Op::DSQRT => {
                self.get(x.b, kind);
                match op { Op::FNEG => self.code().f32_neg(), Op::DNEG => self.code().f64_neg(), _ => self.code().f64_sqrt() };
                self.set(x.a, kind);
            }
            _ if let Some(n) = family(Op::I2L, Op::I2S) => self.convert(x, n),
            Op::LCMP => {
                self.get(x.b, J);
                self.get(x.c, J);
                self.code().i64_gt_s();
                self.get(x.b, J);
                self.get(x.c, J);
                self.code().i64_lt_s().i32_sub();
                self.set(x.a, I);
            }
            Op::FCMPL | Op::DCMPL => self.compare_fp(x, kinds[1], false),
            Op::FCMPG | Op::DCMPG => self.compare_fp(x, kinds[1], true),

            Op::JMP => if to != self.ir.next(i) { self.goto(i as isize, to); },
            _ if op.is_jump() => {
                self.condition(x);
                self.goto_if(i, to);
                if op == Op::AJNULL { self.non_null[x.a as usize] = true; }
            }
            Op::TSWITCH => {
                let mut targets = table_targets(x).map(|t| i.wrapping_add_signed(*t as isize)).collect::<Vec<_>>().into_iter();
                let Some(default) = targets.next() else { unreachable!() };
                let default = self.label(i as isize, default);
                let labels: Vec<u32> = targets.map(|t| self.label(i as isize, t)).collect();
                self.get(x.a, I);
                self.code().i32_const(*x.ptr::<i32>()).i32_sub().br_table(labels, default);
            }
            Op::LSWITCH => {
                let table: *const i32 = x.ptr();
                let cases = std::slice::from_raw_parts(table.add(3) as *const [i32; 2], *table.add(1) as usize);
                for &[key, to] in cases {
                    self.get(x.a, I);
                    self.code().i32_const(key).i32_eq();
                    self.goto_if(i, i.wrapping_add_signed(to as isize));
                }
                self.goto(i as isize, i.wrapping_add_signed(*table.add(2) as isize));
            }

            Op::ARRLEN => {
                self.null_check(x.b, i);
                self.get(x.b, I);
                self.load(I, offset_of!(Obj, len) as u32);
                self.set(x.a, I);
            }
            _ if let Some(t) = family(Op::ALD_B, Op::ALD_A) => {
                self.check_index(x, i);
                self.element_address(x, t);
                self.load_element(t, DATA as u32);
                self.set(x.a, kind);
            }
            Op::AST_A => self.store_reference(x, i),
            _ if let Some(t) = family(Op::AST_B, Op::AST_D) => {
                self.check_index(x, i);
                self.element_address(x, t);
                self.get(x.a, kind);
                self.store_element(t, DATA as u32);
            }
            _ if let Some(t) = family(Op::GETF_B, Op::GETF_A) => {
                self.null_check(x.b, i);
                self.get(x.b, I);
                self.load_element(t, x.imm() as u32);
                self.set(x.a, kind);
            }
            _ if let Some(t) = family(Op::PUTF_B, Op::PUTF_A) => {
                self.null_check(x.b, i);
                self.get(x.b, I);
                self.get(x.a, kind);
                self.store_element(t, x.imm() as u32);
            }
            Op::GETS => { self.code().i32_const(0); self.load(kind, x.u as u32); self.set(x.a, kind); }
            Op::PUTS => { self.code().i32_const(0); self.get(x.a, kind); self.store(kind, x.u as u32); }

            Op::NEW => self.allocate(x, i),
            Op::INST | Op::CAST => self.check_class(x, i),
            Op::GCHK => self.null_check(x.a, i),
            Op::GUARD | Op::GUARDV => {
                self.null_check(x.a, i);
                self.class_of(x.a);
                if op == Op::GUARDV {
                    self.load(I, offset_of!(Class, vt) as u32);
                    self.load(I, (*x.ptr::<Method>()).vidx as u32 * POINTER);
                }
                self.code().i32_const(x.u as i32).i32_ne();
                self.goto_if(i, i + x.b as usize);
            }
            Op::INVS | Op::INVSP | Op::INVV | Op::INVI => self.call(x, i),
            Op::RET | Op::RETV => {
                if op == Op::RETV {
                    self.code().i32_const(0);
                    self.get(x.a, kind);
                    self.store(kind, global!(vm.ret));
                }
                self.code().i32_const(EXIT_RETURNED).return_();
            }
            Op::FREM | Op::DREM | Op::NEWARR | Op::CONCAT | Op::MKLAM | Op::MONIN | Op::MONOUT | Op::SYNCIN | Op::SYNCOUT | Op::TYPESW => self.slow(i),
            // Unresolved or rare: the interpreter does it.
            _ => self.exit(i),
        }
    }

    /// Writes nothing but a register that is not read afterwards.
    fn is_dead(&self, i: usize) -> bool {
        matches!(self.ir.op(i), Op::MOV | Op::LDC | Op::I2L | Op::IADDI | Op::ISUBI) && self.effects[i].def.is_some_and(|d| !has(&self.live_out[i], d))
    }
    /// Opens the scopes that start at `position`. Returns whether one of them is a loop.
    fn open_scopes(&mut self, next: &mut usize, position: isize) -> bool {
        let mut any_loop = false;
        while let Some(s) = self.scopes.get(*next).filter(|s| s.start == position).copied() {
            any_loop |= s.is_loop;
            if s.is_loop { self.code().loop_(BlockType::Empty); } else { self.code().block(BlockType::Empty); }
            self.depth += 1;
            self.open.push(*next);
            *next += 1;
        }
        any_loop
    }
}

/// Instructions that can run in compiled code. An unresolved one always exits, so what follows it is only
/// reached from the interpreter: at the start, and after calls.
unsafe fn reachable(ir: &Ir, m: &Method) -> Vec<bool> {
    let mut seen = vec![false; ir.ins.len() + 1];
    let mut work = vec![0];
    let mut i = 0;
    while i < m.nins as usize {
        let x = &*m.ins.add(i);
        let op = op_of(x);
        i += 1 + if op.has_args() { x.c as usize } else { 0 };
        if op.within(Op::INVS, Op::INVI).is_some() { work.push(ir.map[i]); }
    }
    while let Some(i) = work.pop() {
        if i >= ir.ins.len() || std::mem::replace(&mut seen[i], true) { continue; }
        ir.for_each_target(i, |t| work.push(t));
        if ir.op(i).falls_through() && ir.op(i) < Op::RGETF { work.push(ir.next(i)); }
    }
    seen
}

/// Compiles a method. Returns false, for good, if it cannot be.
pub unsafe fn compile(m: *mut Method) -> bool {
    let done = try_compile(m).is_some();
    if !done { (*m).jcode = jstub_enter; }
    if vm.trace > 1 { eprintln!("[jit] {}{}.{}", if done { "" } else { "refused: " }, text((*(*m).cls).name), text((*m).name)); }
    done
}
unsafe fn try_compile(m: *mut Method) -> Option<()> {
    let method = &mut *m;
    if method.isclinit != 0 || method.nins > 3000 || method.nregs > 900 { return None; }
    let ir = Ir::build(m);
    let len = ir.ins.len();
    let starts: Vec<usize> = std::iter::successors(Some(0), |&i| Some(ir.next(i)).filter(|&n| n < len)).collect();
    let seen = reachable(&ir, method);

    // Blocks and loops
    let mut header = vec![false; len + 1];
    let mut scopes = Scopes(vec![]);
    for &i in starts.iter().filter(|&&i| seen[i]) {
        ir.for_each_target(i, |t| {
            if t <= i { header[t] = true; scopes.add(t as isize, ir.next(i) as isize, true); } else { scopes.add(i as isize, t as isize, false); }
        });
    }
    if !scopes.nest() { return None; }

    // Ways in from the interpreter: loop headers and returns from calls, when they are in no other loop.
    let mut entries = vec![0u32; method.nins as usize + 1];
    entries[0] = 1;
    let mut ways_in = vec![];
    let mut i = 0;
    while i < method.nins as usize {
        let x = &*method.ins.add(i);
        let op = op_of(x);
        let next = i + 1 + if op.has_args() { x.c as usize } else { 0 };
        let is_call = op.within(Op::INVS, Op::INVI).is_some();
        let from = if is_call { next } else { i };
        let to = ir.map[from];
        i = next;
        if !(is_call || (header[to] && ir.body[to] == 0)) || !seen[to] || entries[from] != 0 || ways_in.len() == MAX_ENTRIES { continue; }
        if scopes.0.iter().any(|s| s.is_loop && s.start < to as isize && (to as isize) < s.end) { continue; }
        ways_in.push(to);
        entries[from] = ways_in.len() as u32 + 1;
    }
    for &to in &ways_in { scopes.add(-1, to as isize, false); }
    if !scopes.nest() { return None; }
    // Outermost first.
    scopes.0.sort_by_key(|s| (s.start, -s.end, s.is_loop));

    let regs = ir.fp.len();
    let mut c = Compiler {
        ir, f: Function::new([]), ids: vec![[None; 4]; regs], typed: vec![], effects: vec![Effects::default(); len], locals: vec![], live_in: vec![], live_out: vec![],
        written: vec![], non_null: vec![false; regs], scopes: scopes.0, open: vec![], depth: 0, failed: false,
    };
    for &i in &starts { c.effects[i] = c.find_effects(i); }
    if c.typed.len() > 8000 { return None; }
    c.find_live(&starts);

    // Locals are declared by type.
    let mut groups = vec![(FIRST_REGISTER - BASE, ValType::I32)];
    c.locals = vec![0; c.typed.len()];
    let mut next_local = FIRST_REGISTER;
    for k in KINDS {
        let first = next_local;
        for (local, _) in c.locals.iter_mut().zip(&c.typed).filter(|(_, t)| t.1 == k) { *local = next_local; next_local += 1; }
        groups.push((next_local - first, k.wasm()));
    }
    c.f = Function::new(groups);

    c.code().local_get(FRAME).i32_const(HEADER as i32).i32_sub().local_set(BASE).i32_const(TICK).local_set(COUNTDOWN);
    let mut next_scope = 0;
    c.open_scopes(&mut next_scope, -1);
    if !ways_in.is_empty() {
        c.code().local_get(ENTRY);
        c.open_if(BlockType::Empty);
        for (n, &to) in ways_in.iter().enumerate() {
            c.code().local_get(ENTRY).i32_const(n as i32 + 1).i32_eq();
            c.open_if(BlockType::Empty);
            c.reload(&c.live_in[to].clone());
            c.goto(-2, to);
            c.close();
        }
        c.close();
    }
    c.reload(&c.live_in[0].clone());
    // `this`, unless something else reuses its register.
    let this_is_constant = method.flags & ACC_STATIC == 0 && c.ids[0][I as usize].is_some_and(|k| !has(&c.written, k));
    for &i in &starts {
        let mut joins = false;
        while c.open.last().is_some_and(|&s| c.scopes[s].end <= i as isize) { c.close(); c.open.pop(); joins = true; }
        joins |= c.open_scopes(&mut next_scope, i as isize);
        if joins { c.non_null.fill(false); }
        if this_is_constant { c.non_null[0] = true; }
        if !seen[i] { continue; }
        if header[i] {
            c.code().local_get(COUNTDOWN).i32_const(1).i32_sub().local_tee(COUNTDOWN).i32_eqz();
            c.open_if(BlockType::Empty);
            c.code().call(TICK_FUNCTION);
            c.exit_if(i);
            c.code().i32_const(TICK).local_set(COUNTDOWN);
            c.close();
        }
        if !c.is_dead(i) { c.emit(i); }
    }
    while c.open.pop().is_some() { c.close(); }
    c.code().unreachable().end();
    if c.failed || c.depth != 0 { return None; }

    let module = module(&c.f);
    let index = jit(module.as_ptr(), module.len());
    if index == 0 { return None; }
    method.jmap = Vec::leak(entries).as_mut_ptr();
    method.jcode = index as usize as *mut u8;
    Some(())
}

/// Wraps a function in a module, which imports from the VM: memory `m`, function table `t`, and the
/// runtime functions `s` (slow), `i` (inline cache miss) and `k` (tick).
fn module(f: &Function) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32, ValType::I32], [ValType::I32]);
    types.ty().function([], [ValType::I32]);
    let mut imports = ImportSection::new();
    imports.import("e", "m", MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None });
    imports.import("e", "t", TableType { element_type: RefType::FUNCREF, table64: false, minimum: 0, maximum: None, shared: false });
    for (name, t) in [("s", 0), ("i", 0), ("k", 1)] { imports.import("e", name, EntityType::Function(t)); }
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut exports = ExportSection::new();
    exports.export("f", ExportKind::Func, ITSELF);
    let mut code = CodeSection::new();
    code.function(f);
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}
