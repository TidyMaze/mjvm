//! ARM64 compiler: same design as `jit_x64`, for Linux and macOS.
//!
//! x19 = Java frame, w20 = loop iterations left in the time slice, x21 = `vm`. x0 to x2, x16, x17,
//! v0 and v1 are scratch; the others hold virtual registers, except x18, which systems reserve.
//! The native stack only holds return addresses, 16 bytes each to keep it aligned.

use crate::asm_arm64::{self as asm, cond, Access, Asm, Jump, Reg, DOUBLE, TMP, W, X, ZR};
use crate::asm_arm64::{ADD, AND, EOR, LDR, LDR_D, LDR_W, MUL, ORR, SBFM, STR_D, STR_W, SUB, UBFM};
use crate::cores::publish;
use crate::heap::sizeclass;
use crate::interp::VOLATILE;
use crate::ir::{table_targets, Ir};
use crate::op::Op;
use crate::regalloc::{entry_points, members, Registers, Set, Shape, Saved};
use crate::runtime::{cache_miss, call_native, run_slow};
use crate::scalar::build_objects;
use crate::thread::HEADER_FLAGS;
use crate::translate::NOREG;
use crate::vm::*;
use std::mem::offset_of;
use std::ptr::null_mut;

const CODE_SIZE: usize = 32 << 20;
const FRAME: Reg = 19;
const TICKS: Reg = 20;
const VMR: Reg = 21;
/// Registers holding virtual registers. Floating point ones are v2 to v31.
const GENERAL: [Reg; 20] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 22, 23, 24, 25, 26, 27, 28];

struct Jit {
    asm: Asm,
    /// Shared tail of exits: returns to the interpreter, which continues at the instruction in x0.
    exit: usize,
}
static JIT: Global<Option<Jit>> = Global::new(None);

macro_rules! vm_offset { ($($f:tt)*) => { offset_of!(VM, $($f)*) as i32 }; }

// ---- Compilation of one method

#[derive(Clone, Copy)]
enum Target {
    Label,
    /// Leave after saving registers and frames, or when that is already done.
    Exit,
    SavedExit,
}
enum Fix { Jump(Jump, usize, Target), TableEntry(usize, usize) }

struct Compiler<'a> {
    asm: &'a mut Asm,
    ir: Ir,
    regs: Registers,
    /// Known not to be null here, and everywhere.
    non_null: Set,
    always_non_null: Set,
    fixes: Vec<Fix>,
    shape: Shape,
    saved: Saved,
}

/// How to load and store one element type.
struct Memory { load: Access, store: Access, fp: bool }
/// Indexed like `type_index`.
const MEMORY: [Memory; 8] = [
    Memory { load: asm::LDRSB, store: asm::STRB, fp: false },
    Memory { load: asm::LDRH, store: asm::STRH, fp: false },
    Memory { load: asm::LDRSH, store: asm::STRH, fp: false },
    Memory { load: LDR_W, store: STR_W, fp: false },
    Memory { load: LDR, store: asm::STR, fp: false },
    Memory { load: asm::LDR_S, store: asm::STR_S, fp: true },
    Memory { load: LDR_D, store: STR_D, fp: true },
    Memory { load: LDR, store: asm::STR, fp: false },
];

impl Compiler<'_> {
    fn bit(&self, v: usize) -> Set { self.regs.bit(v) }
    fn loc(&self, v: usize) -> Option<Reg> { self.regs.loc(v) }
    fn home(&self, v: usize) -> i32 { self.ir.home[v] as i32 * 8 }

    // ---- Moving virtual registers around
    fn load(&mut self, w: bool, r: Reg, v: usize) {
        match self.loc(v) {
            None => self.asm.mem(if w { LDR } else { LDR_W }, r, FRAME, self.home(v)),
            Some(l) if l != r || !w => self.asm.mov(w, r, l), // on 32 bits, it also clears the upper half
            _ => {}
        }
    }
    /// Register holding v, loaded into `scratch` if it is in memory.
    fn get(&mut self, w: bool, v: usize, scratch: Reg) -> Reg {
        self.loc(v).unwrap_or_else(|| { self.load(w, scratch, v); scratch })
    }
    /// Register to compute v in.
    fn dest(&self, v: usize, scratch: Reg) -> Reg { self.loc(v).unwrap_or(scratch) }
    fn set(&mut self, v: usize, r: Reg) {
        match self.loc(v) {
            None => self.asm.store(r, FRAME, self.home(v)),
            Some(l) if l != r => self.asm.mov(X, l, r),
            _ => {}
        }
    }
    fn fp_get(&mut self, v: usize, scratch: Reg) -> Reg {
        self.loc(v).unwrap_or_else(|| { self.asm.mem(LDR_D, scratch, FRAME, self.home(v)); scratch })
    }
    fn fp_set(&mut self, v: usize, d: Reg) {
        match self.loc(v) {
            None => self.asm.mem(STR_D, d, FRAME, self.home(v)),
            Some(l) if l != d => self.asm.fp2(asm::FMOV | DOUBLE, l, d),
            _ => {}
        }
    }
    /// Writes registers to their home in the frame.
    fn spill(&mut self, s: Set) {
        for c in members(s & self.regs.written & !self.saved.clean) {
            let (Some(r), v) = (self.regs.color[c], self.regs.vreg[c]) else { continue };
            self.asm.mem(if self.ir.fp[v] { STR_D } else { asm::STR }, r, FRAME, self.home(v));
        }
    }
    fn reload(&mut self, s: Set) {
        for c in members(s) {
            let (Some(r), v) = (self.regs.color[c], self.regs.vreg[c]) else { continue };
            self.asm.mem(if self.ir.fp[v] { LDR_D } else { LDR }, r, FRAME, self.home(v));
        }
    }
    /// Stores a constant. Clobbers x17.
    fn store_imm(&mut self, base: Reg, disp: i32, v: u64) {
        self.asm.mov_imm(TMP, v);
        self.asm.store(TMP, base, disp);
    }

    // ---- Leaving compiled code
    fn jump(&mut self, j: Jump, to: usize) { self.fixes.push(Fix::Jump(j, to, Target::Label)); }
    fn jump_if(&mut self, c: u8, to: usize) { let j = self.asm.b_if(c); self.jump(j, to); }
    fn goto(&mut self, to: usize) { let j = self.asm.b(); self.jump(j, to); }
    fn exit(&mut self, j: Jump, i: usize) { self.fixes.push(Fix::Jump(j, i, Target::Exit)); }
    fn exit_if(&mut self, c: u8, i: usize) { let j = self.asm.b_if(c); self.exit(j, i); }
    /// Calls the runtime, and exits if it says so.
    fn call_runtime(&mut self, function: *const (), i: usize) {
        self.asm.add_imm(X, 0, FRAME, self.frame_offset(i) as i64);
        self.asm.mov_imm(1, self.ir.origin[i] as u64);
        self.asm.mov_imm(16, function as u64);
        self.asm.blr(16);
        let j = self.asm.b_not_zero(W, 0);
        self.fixes.push(Fix::Jump(j, i, Target::SavedExit));
    }

    fn frame_offset(&self, i: usize) -> i32 { self.ir.bodies[self.ir.body[i] as usize].base as i32 * 8 }
    /// Writes the headers of frames that only exist because of inlining. `for_good`: on every path to what follows. Clobbers x1 and x17.
    fn write_frames(&mut self, body: usize, for_good: bool) {
        if body == 0 { return; }
        let b = &self.ir.bodies[body];
        let (caller, call, method, offset) = (b.caller, b.call as u64, b.method as u64, b.base as i32 * 8);
        let caller_offset = self.ir.bodies[caller].base as i32 * 8;
        self.write_frames(caller, for_good);
        if self.saved.needs_call(caller, call, for_good) { self.store_imm(FRAME, caller_offset - 16, call); }
        if !self.saved.needs_header(body, for_good) { return; }
        self.store_imm(FRAME, offset - 24, method);
        self.asm.add_imm(X, 1, FRAME, caller_offset as i64);
        self.asm.store(1, FRAME, offset - 8);
    }
    /// Runs an instruction in the runtime.
    fn slow(&mut self, i: usize) {
        self.spill(self.regs.live_in[i]);
        self.write_frames(self.ir.body[i] as usize, false);
        self.call_runtime(run_slow as *const (), i);
        self.saved.at_call(self.ir.body[i] as usize, 0); // the runtime wrote it
        self.reload(self.regs.live_out[i]);
    }
    /// Exits if v, held in r, is null.
    fn null_check(&mut self, v: usize, r: Reg, i: usize) {
        if (self.non_null | self.always_non_null) & self.bit(v) != 0 { return; }
        let j = self.asm.b_zero(X, r);
        self.exit(j, i);
        self.non_null |= self.bit(v);
    }

    // ---- Emission helpers. `i` is an index in `ir.ins`, `x` the instruction there.
    fn alu(&mut self, w: bool, op: u32, x: &Ins) {
        let d = self.dest(x.a as usize, 0);
        let (n, m) = (self.get(w, x.b as usize, 0), self.get(w, x.c as usize, 1));
        self.asm.rrr(w, op, d, n, m);
        self.set(x.a as usize, d);
    }
    fn add_imm(&mut self, w: bool, x: &Ins, v: i64) {
        let d = self.dest(x.a as usize, 0);
        let n = self.get(w, x.b as usize, 0);
        self.asm.add_imm(w, d, n, v);
        self.set(x.a as usize, d);
    }
    fn logic_imm(&mut self, w: bool, op: u32, x: &Ins) {
        let d = self.dest(x.a as usize, 0);
        let n = self.get(w, x.b as usize, 0);
        self.asm.logic_imm(w, op, d, n, x.imm() as i64);
        self.set(x.a as usize, d);
    }
    /// `op`: None for a left shift, else SBFM or UBFM.
    fn shift_imm(&mut self, w: bool, op: Option<u32>, x: &Ins) {
        let d = self.dest(x.a as usize, 0);
        let n = self.get(w, x.b as usize, 0);
        let by = x.imm() as u8 & if w { 63 } else { 31 };
        match op { None => self.asm.shl_imm(w, d, n, by), Some(op) => self.asm.shr_imm(w, op, d, n, by) }
        self.set(x.a as usize, d);
    }
    fn multiply_imm(&mut self, w: bool, x: &Ins) {
        let imm = x.imm();
        let d = self.dest(x.a as usize, 0);
        let n = self.get(w, x.b as usize, 0);
        if imm > 0 && imm & (imm - 1) == 0 {
            self.asm.shl_imm(w, d, n, imm.trailing_zeros() as u8);
        } else {
            self.asm.mov_imm(TMP, imm as i64 as u64);
            self.asm.rrr(w, MUL, d, n, TMP);
        }
        self.set(x.a as usize, d);
    }
    /// The processor gives MIN / -1 = MIN, as Java wants.
    fn divide_by(&mut self, w: bool, remainder: bool, x: &Ins, m: Reg) {
        let d = self.dest(x.a as usize, 0);
        let n = self.get(w, x.b as usize, 0);
        if remainder {
            self.asm.rrr(w, asm::SDIV, 2, n, m);
            self.asm.msub(w, d, 2, m, n);
        } else {
            self.asm.rrr(w, asm::SDIV, d, n, m);
        }
        self.set(x.a as usize, d);
    }
    fn divide(&mut self, w: bool, remainder: bool, x: &Ins, i: usize) {
        let m = self.get(w, x.c as usize, 1);
        let j = self.asm.b_zero(w, m);
        self.exit(j, i);
        self.divide_by(w, remainder, x, m);
    }
    fn divide_imm(&mut self, w: bool, remainder: bool, x: &Ins) {
        let by = x.imm();
        if w || by < 2 {
            self.asm.mov_imm(1, by as i64 as u64);
            return self.divide_by(w, remainder, x, 1);
        }
        // Multiply by the inverse, rounded up, then add one to negative quotients.
        let log = 32 - (by - 1).leading_zeros();
        let n = self.get(W, x.b as usize, 0);
        self.asm.bits(X, SBFM, 2, n, 0, 31);
        self.asm.mov_imm(TMP, (1u64 << (31 + log)) / by as u64 + 1);
        self.asm.rrr(X, MUL, 2, 2, TMP);
        self.asm.shr_imm(X, SBFM, 2, 2, 31 + log as u8);
        self.asm.shr_imm(W, UBFM, 1, n, 31);
        self.asm.rrr(W, ADD, 2, 2, 1);
        let d = self.dest(x.a as usize, 0);
        if remainder {
            self.asm.mov_imm(TMP, by as u64);
            self.asm.msub(W, d, 2, TMP, n);
        } else {
            self.asm.mov(W, d, 2);
        }
        self.set(x.a as usize, d);
    }
    fn fp_alu(&mut self, op: u32, x: &Ins) {
        let d = self.dest(x.a as usize, 0);
        let (n, m) = (self.fp_get(x.b as usize, 0), self.fp_get(x.c as usize, 1));
        self.asm.fp3(op, d, n, m);
        self.fp_set(x.a as usize, d);
    }
    fn fp_unary(&mut self, op: u32, x: &Ins) {
        let d = self.dest(x.a as usize, 0);
        let n = self.fp_get(x.b as usize, 0);
        self.asm.fp2(op, d, n);
        self.fp_set(x.a as usize, d);
    }
    /// Checks an array access, and returns the registers of the array and of the index.
    fn array(&mut self, x: &Ins, i: usize) -> (Reg, Reg) {
        let a = self.get(X, x.b as usize, 2);
        self.null_check(x.b as usize, a, i);
        let index = self.get(W, x.c as usize, 1);
        self.asm.mem(LDR_W, 16, a, offset_of!(Obj, len) as i32);
        self.asm.cmp(W, index, 16);
        self.exit_if(cond::ABOVE_EQ, i);
        (a, index)
    }
    /// Loads v from memory, or stores it there.
    fn load_value(&mut self, t: &Memory, v: usize, base: Reg, disp: i32) {
        let d = self.dest(v, 0);
        self.asm.mem(t.load, d, base, disp);
        if t.fp { self.fp_set(v, d) } else { self.set(v, d) }
    }
    fn store_value(&mut self, t: &Memory, v: usize, base: Reg, disp: i32) {
        let r = if t.fp { self.fp_get(v, 0) } else { self.get(X, v, 0) };
        self.asm.mem(t.store, r, base, disp);
    }

    unsafe fn store_reference(&mut self, x: &Ins, i: usize) {
        let (array, _) = self.array(x, i);
        let v = self.get(X, x.a as usize, 0);
        // Fine without a subclass check: null, the exact class, and Object[].
        let null = self.asm.b_zero(X, v);
        self.asm.load(1, array, offset_of!(Obj, cls) as i32);
        self.asm.load(1, 1, offset_of!(Class, elem) as i32);
        self.asm.load(16, v, offset_of!(Obj, cls) as i32);
        self.asm.cmp(X, 1, 16);
        let exact = self.asm.b_if(cond::EQ);
        self.asm.load(16, 16, offset_of!(Class, seen) as i32);
        self.asm.cmp(X, 1, 16);
        let seen = self.asm.b_if(cond::EQ);
        self.asm.mov_imm(16, vm.object as u64);
        self.asm.cmp(X, 1, 16);
        let any = self.asm.b_if(cond::EQ);
        self.slow(i);
        let done = self.asm.b();
        for j in [null, exact, seen, any] { self.asm.land(j); }
        let index = self.get(W, x.c as usize, 1);
        self.asm.add_index(16, array, index, 3);
        self.asm.add_imm(X, 16, 16, DATA as i64);
        self.asm.store_release(v, 16);
        self.asm.land(done);
    }
    /// Takes or releases a monitor that is free, or held once by this thread. The runtime does the rest,
    /// also when another processor touches the word at the same time.
    unsafe fn monitor(&mut self, i: usize, enter: bool) {
        match self.ir.monitor(i) {
            Ok(v) => { self.load(X, 2, v); self.null_check(v, 2, i); }
            Err(class) => self.asm.mov_imm(2, class as u64),
        }
        self.asm.add_imm(X, 16, 2, offset_of!(Obj, lw) as i64);
        self.asm.mem(LDR_W, 1, VMR, vm_offset!(me));
        self.asm.load_exclusive(0, 16, enter);
        if enter {
            self.asm.shr_imm(W, asm::UBFM, 2, 0, 20); // owner
            self.asm.rrr(W, asm::ORR, 1, 1, 0);
        } else {
            self.asm.rrr(W, asm::EOR, 1, 1, 0); // leaves the bits of the collector, if nothing else is there
            self.asm.shr_imm(W, asm::UBFM, 2, 1, HEADER_FLAGS.count_ones() as u8);
        }
        let busy = self.asm.b_not_zero(W, 2);
        self.asm.store_exclusive(2, 1, 16, !enter);
        let done = self.asm.b_zero(W, 2);
        self.asm.land(busy);
        self.slow(i);
        self.asm.land(done);
    }
    /// Bump allocation; the runtime takes over when the run is full.
    unsafe fn allocate(&mut self, x: &Ins, i: usize) {
        let k: *mut Class = x.ptr();
        let Some((class, size)) = sizeclass((*k).isize) else { return self.slow(i) };
        let run = vm_offset!(run) + (class * size_of::<Run>()) as i32;
        self.asm.load(0, VMR, run + offset_of!(Run, cur) as i32);
        self.asm.load(2, VMR, run + offset_of!(Run, end) as i32);
        self.asm.add_imm(X, 1, 0, size as i64);
        self.asm.cmp(X, 1, 2);
        let full = self.asm.b_if(cond::ABOVE);
        self.asm.store(1, VMR, run + offset_of!(Run, cur) as i32);
        self.store_imm(0, offset_of!(Obj, cls) as i32, k as u64);
        self.asm.mem(LDR_W, 1, VMR, vm_offset!(epoch));
        self.asm.mem(STR_W, 1, 0, offset_of!(Obj, lw) as i32);
        if self.ir.op(i) == Op::MKLAM {
            for (v, offset, t) in self.ir.captures(i) {
                let t = &MEMORY[t];
                let r = if t.fp { self.fp_get(v, 0) } else { self.get(X, v, 1) };
                self.asm.mem(t.store, r, 0, offset);
            }
        }
        self.set(x.a as usize, 0);
        let end = self.asm.b();
        self.asm.land(full);
        self.slow(i);
        self.asm.land(end);
    }
    /// Offset of the entry of `k` in the `supers` table of its subclasses, if it has one.
    unsafe fn supers_offset(k: *mut Class) -> Option<i32> {
        let k = &*k;
        (k.flags & ACC_INTERFACE == 0 && k.elem.is_null() && k.depth < 8).then(|| offset_of!(Class, supers) as i32 + 8 * k.depth)
    }
    unsafe fn check_cast(&mut self, x: &Ins, i: usize) {
        let o = self.get(X, x.a as usize, 2);
        let mut fine = vec![self.asm.b_zero(X, o)];
        self.asm.load(1, o, offset_of!(Obj, cls) as i32);
        self.asm.mov_imm(0, x.u);
        self.asm.cmp(X, 1, 0);
        fine.push(self.asm.b_if(cond::EQ));
        self.asm.load(1, 1, Self::supers_offset(x.ptr()).unwrap_or(offset_of!(Class, seen) as i32));
        self.asm.cmp(X, 0, 1);
        fine.push(self.asm.b_if(cond::EQ));
        self.slow(i);
        for j in fine { self.asm.land(j); }
    }
    unsafe fn instance_of(&mut self, x: &Ins, i: usize) {
        let Some(offset) = Self::supers_offset(x.ptr()) else { return self.instance_of_interface(x, i) };
        let o = self.get(X, x.b as usize, 2);
        self.asm.mov(X, 0, o); // null gives 0
        let null = self.asm.b_zero(X, o);
        self.asm.load(1, o, offset_of!(Obj, cls) as i32);
        self.asm.load(1, 1, offset);
        self.asm.mov_imm(16, x.u);
        self.asm.cmp(X, 1, 16);
        self.asm.cset(0, cond::EQ);
        self.asm.land(null);
        self.set(x.a as usize, 0);
    }
    /// Same for an interface or an array class: only a recent "yes" is quick.
    unsafe fn instance_of_interface(&mut self, x: &Ins, i: usize) {
        let o = self.get(X, x.b as usize, 2);
        self.asm.mov(X, 0, o); // null gives 0
        let null = self.asm.b_zero(X, o);
        self.asm.load(1, o, offset_of!(Obj, cls) as i32);
        self.asm.load(1, 1, offset_of!(Class, seen) as i32);
        self.asm.mov_imm(16, x.u);
        self.asm.cmp(X, 1, 16);
        self.asm.cset(0, cond::EQ);
        let seen = self.asm.b_if(cond::EQ);
        self.slow(i);
        let end = self.asm.b();
        self.asm.land(null);
        self.asm.land(seen);
        self.set(x.a as usize, 0);
        self.asm.land(end);
    }

    /// Table of addresses, right after the jump that reads it.
    unsafe fn table_switch(&mut self, x: &Ins, i: usize) {
        let low = *x.ptr::<i32>();
        let mut targets = table_targets(x).map(|t| i.wrapping_add_signed(*t as isize));
        let Some(default) = targets.next() else { unreachable!() };
        let targets: Vec<usize> = targets.collect();
        let r = self.get(W, x.a as usize, 1);
        self.asm.add_imm(W, 1, r, -(low as i64));
        self.asm.cmp_imm(W, 1, targets.len() as i64);
        self.jump_if(cond::ABOVE_EQ, default);
        // Four instructions, then the table on a multiple of 8.
        self.asm.align(8);
        self.asm.adr(16, 16);
        self.asm.add_index(16, 16, 1, 3);
        self.asm.load(16, 16, 0);
        self.asm.br(16);
        for t in targets {
            self.fixes.push(Fix::TableEntry(self.asm.pos, t));
            self.asm.long(0);
        }
    }
    fn binary_search(&mut self, r: Reg, cases: &[[i32; 2]], default: usize, i: usize) {
        if cases.is_empty() { return self.goto(default); }
        let middle = (cases.len() - 1) / 2;
        let [key, to] = cases[middle];
        self.asm.cmp_imm(W, r, key as i64);
        self.jump_if(cond::EQ, i.wrapping_add_signed(to as isize));
        if cases.len() == 1 { return self.goto(default); }
        let greater = self.asm.b_if(cond::GT);
        self.binary_search(r, &cases[..middle], default, i);
        self.asm.land(greater);
        self.binary_search(r, &cases[middle + 1..], default, i);
    }

    /// Arguments go straight to the new frame, and every register is saved by the caller.
    unsafe fn call(&mut self, x: &Ins, i: usize) {
        let op = self.ir.op(i);
        let args: Vec<usize> = self.ir.args(i).iter().map(|&r| r as usize).collect();
        let body = self.ir.body[i] as usize;
        let frame = self.frame_offset(i);
        let callee = self.ir.frame_after(body) as i32 * 8;
        let result = (x.a != NOREG).then_some(x.a as usize);
        let live = self.regs.live_out[i] & !result.map_or(0, |v| self.bit(v));
        if op != Op::INVS { let o = self.get(X, args[0], 0); self.null_check(args[0], o, i); }
        self.asm.add_imm(X, 2, FRAME, callee as i64);
        self.asm.load(16, VMR, vm_offset!(limit));
        self.asm.cmp(X, 2, 16);
        self.exit_if(cond::ABOVE, i);
        self.write_frames(body, true);
        // An interface call may exit half way, and then needs everything.
        let saved = if op == Op::INVI { self.regs.live_in[i] } else { live | self.regs.live_in_handlers(&self.ir, i) };
        self.spill(saved);
        self.saved.clean |= saved;
        for (n, &v) in args.iter().enumerate() {
            let slot = callee + n as i32 * 8;
            match self.loc(v) {
                Some(r) if self.ir.fp[v] => self.asm.mem(STR_D, r, FRAME, slot),
                _ => { let r = self.get(X, v, 1); self.asm.store(r, FRAME, slot); }
            }
        }
        // x0 = method
        match op {
            Op::INVV => {
                let o = self.get(X, args[0], 0);
                self.asm.load(0, o, offset_of!(Obj, cls) as i32);
                self.asm.load(0, 0, offset_of!(Class, vt) as i32);
                self.asm.load(0, 0, (*x.ptr::<Method>()).vidx as i32 * 8);
            }
            Op::INVI => {
                let o = self.get(X, args[0], 0);
                self.asm.load(1, o, offset_of!(Obj, cls) as i32);
                self.asm.mov_imm(2, x.u);
                let seen = (*x.ptr::<ICall>()).n.clamp(1, 4) as i32;
                let found: Vec<_> = (0..seen).map(|n| {
                    let entry = offset_of!(ICall, e) as i32 + n * size_of::<ICallEntry>() as i32;
                    self.asm.load(16, 2, entry + offset_of!(ICallEntry, k) as i32);
                    self.asm.load(0, 2, entry + offset_of!(ICallEntry, m) as i32);
                    self.asm.cmp(X, 1, 16);
                    // Another thread may be adding the entry: the method can still look null.
                    let other = self.asm.b_if(cond::NE);
                    let found = self.asm.b_not_zero(X, 0);
                    self.asm.land(other);
                    found
                }).collect();
                self.call_runtime(cache_miss as *const (), i);
                self.asm.load(0, VMR, vm_offset!(ret));
                for j in found { self.asm.land(j); }
            }
            _ => self.asm.mov_imm(0, x.u),
        }
        self.saved.at_call(body, self.ir.origin[i] as u64);
        // Frame headers, then the call.
        self.store_imm(FRAME, frame - 16, self.ir.origin[i] as u64);
        self.asm.add_imm(X, 1, FRAME, frame as i64);
        self.asm.store(1, FRAME, callee - 8);
        self.asm.store(0, FRAME, callee - 24);
        self.asm.add_imm(X, FRAME, FRAME, callee as i64);
        self.asm.load(16, 0, offset_of!(Method, jcode) as i32);
        self.asm.blr(16);
        if frame != 0 { self.asm.add_imm(X, FRAME, FRAME, -(frame as i64)); }
        self.reload(live & !self.regs.idle_after(&self.ir, &self.shape, i));
        if let Some(v) = result {
            if self.regs.candidate[v].is_some() && self.regs.live_out[i] & self.bit(v) == 0 { return; }
            match self.loc(v) {
                Some(d) if self.ir.fp[v] => self.asm.fp2(asm::FMOV_TO_FP, d, 0),
                _ => self.set(v, 0),
            }
        }
    }

    unsafe fn emit(&mut self, i: usize) {
        let x = &self.ir.ins[i].clone();
        let op = self.ir.op(i);
        let (a, b, c) = (x.a as usize, x.b as usize, x.c as usize);
        let to = i.wrapping_add_signed(x.target() as isize);
        const INT_CONDITIONS: [u8; 6] = [cond::EQ, cond::NE, cond::LT, cond::GE, cond::GT, cond::LE];
        // < !< <= !<= == !=. NaN makes a comparison "above", and none of the others.
        const FP_CONDITIONS: [u8; 6] = [cond::NEGATIVE, cond::NOT_NEGATIVE, cond::BELOW_EQ, cond::ABOVE, cond::EQ, cond::NE];
        let family = |first: Op, last: Op| op.within(first, last);
        let imm = || x.imm() as i64;
        let mut result_non_null = false;
        match op {
            Op::NOP => {}
            Op::MOV => {
                if self.ir.fp[a] {
                    let r = self.fp_get(b, self.dest(a, 0));
                    self.fp_set(a, r);
                } else {
                    let r = self.get(X, b, self.dest(a, 0));
                    self.set(a, r);
                }
                result_non_null = self.non_null & self.bit(b) != 0;
            }
            Op::LDC => match self.loc(a) {
                Some(d) if self.ir.fp[a] => {
                    let r = if x.u == 0 { ZR } else { self.asm.mov_imm(0, x.u); 0 };
                    self.asm.fp2(asm::FMOV_TO_FP, d, r);
                }
                _ => { let r = self.dest(a, 0); self.asm.mov_imm(r, x.u); self.set(a, r); }
            },

            Op::IADD => self.alu(W, ADD, x), Op::LADD => self.alu(X, ADD, x),
            Op::ISUB => self.alu(W, SUB, x), Op::LSUB => self.alu(X, SUB, x),
            Op::IMUL => self.alu(W, MUL, x), Op::LMUL => self.alu(X, MUL, x),
            Op::IAND => self.alu(W, AND, x), Op::LAND => self.alu(X, AND, x),
            Op::IOR => self.alu(W, ORR, x), Op::LOR => self.alu(X, ORR, x),
            Op::IXOR => self.alu(W, EOR, x), Op::LXOR => self.alu(X, EOR, x),
            Op::IADDI => self.add_imm(W, x, imm()), Op::LADDI => self.add_imm(X, x, imm()),
            Op::ISUBI => self.add_imm(W, x, -imm()), Op::LSUBI => self.add_imm(X, x, -imm()),
            Op::IANDI => self.logic_imm(W, AND, x), Op::LANDI => self.logic_imm(X, AND, x),
            Op::IORI => self.logic_imm(W, ORR, x), Op::LORI => self.logic_imm(X, ORR, x),
            Op::IXORI => self.logic_imm(W, EOR, x), Op::LXORI => self.logic_imm(X, EOR, x),
            Op::IMULI => self.multiply_imm(W, x), Op::LMULI => self.multiply_imm(X, x),
            // Shifts by a register only look at its low 5 or 6 bits, as Java wants.
            Op::ISHL => self.alu(W, asm::LSLV, x), Op::ISHR => self.alu(W, asm::ASRV, x), Op::IUSHR => self.alu(W, asm::LSRV, x),
            Op::LSHL => self.alu(X, asm::LSLV, x), Op::LSHR => self.alu(X, asm::ASRV, x), Op::LUSHR => self.alu(X, asm::LSRV, x),
            Op::ISHLI => self.shift_imm(W, None, x), Op::ISHRI => self.shift_imm(W, Some(SBFM), x), Op::IUSHRI => self.shift_imm(W, Some(UBFM), x),
            Op::LSHLI => self.shift_imm(X, None, x), Op::LSHRI => self.shift_imm(X, Some(SBFM), x), Op::LUSHRI => self.shift_imm(X, Some(UBFM), x),
            Op::IDIV | Op::IREM => self.divide(W, op == Op::IREM, x, i),
            Op::LDIV | Op::LREM => self.divide(X, op == Op::LREM, x, i),
            Op::IDIVI | Op::IREMI => self.divide_imm(W, op == Op::IREMI, x),
            Op::LDIVI | Op::LREMI => self.divide_imm(X, op == Op::LREMI, x),

            Op::FADD => self.fp_alu(asm::FADD, x), Op::DADD => self.fp_alu(asm::FADD | DOUBLE, x),
            Op::FSUB => self.fp_alu(asm::FSUB, x), Op::DSUB => self.fp_alu(asm::FSUB | DOUBLE, x),
            Op::FMUL => self.fp_alu(asm::FMUL, x), Op::DMUL => self.fp_alu(asm::FMUL | DOUBLE, x),
            Op::FDIV => self.fp_alu(asm::FDIV, x), Op::DDIV => self.fp_alu(asm::FDIV | DOUBLE, x),
            Op::FNEG => self.fp_unary(asm::FNEG, x), Op::DNEG => self.fp_unary(asm::FNEG | DOUBLE, x),
            Op::F2D => self.fp_unary(asm::FCVT_TO_DOUBLE, x), Op::D2F => self.fp_unary(asm::FCVT_TO_SINGLE, x),
            Op::DSQRT => self.fp_unary(asm::FSQRT | DOUBLE, x),
            Op::INEG | Op::LNEG => {
                let (w, d) = (op == Op::LNEG, self.dest(a, 0));
                let m = self.get(w, b, 0);
                self.asm.rrr(w, SUB, d, ZR, m);
                self.set(a, d);
            }
            Op::I2L | Op::L2I | Op::I2B | Op::I2C | Op::I2S => {
                let (w, code, last) = match op { Op::I2L => (X, SBFM, 31), Op::L2I => (W, UBFM, 31), Op::I2B => (W, SBFM, 7), Op::I2C => (W, UBFM, 15), _ => (W, SBFM, 15) };
                let d = self.dest(a, 0);
                let n = self.get(W, b, 0);
                self.asm.bits(w, code, d, n, 0, last);
                self.set(a, d);
            }
            Op::I2F | Op::I2D | Op::L2F | Op::L2D => {
                let (w, precision) = (matches!(op, Op::L2F | Op::L2D), if matches!(op, Op::I2F | Op::L2F) { 0 } else { DOUBLE });
                let d = self.dest(a, 0);
                let n = self.get(w, b, 0);
                self.asm.convert(w, asm::SCVTF | precision, d, n);
                self.fp_set(a, d);
            }
            // Out of range or NaN: the processor gives what Java wants.
            Op::F2I | Op::D2I | Op::F2L | Op::D2L => {
                let (w, precision) = (matches!(op, Op::F2L | Op::D2L), if matches!(op, Op::F2I | Op::F2L) { 0 } else { DOUBLE });
                let d = self.dest(a, 0);
                let n = self.fp_get(b, 0);
                self.asm.convert(w, asm::FCVTZS | precision, d, n);
                self.set(a, d);
            }
            Op::LCMP => {
                let (n, m) = (self.get(X, b, 0), self.get(X, c, 1));
                self.asm.cmp(X, n, m);
                self.asm.cset(0, cond::NE);
                self.asm.neg_if(0, cond::LT);
                self.set(a, 0);
            }

            _ if let Some((w, k)) = family(Op::IJEQ, Op::IJLE).map(|k| (W, k)).or(family(Op::LJEQ, Op::LJLE).map(|k| (X, k))) => {
                let (n, m) = (self.get(w, a, 0), self.get(w, b, 1));
                self.asm.cmp(w, n, m);
                self.jump_if(INT_CONDITIONS[k], to);
            }
            _ if let Some((w, k)) = family(Op::IJEQI, Op::IJLEI).map(|k| (W, k)).or(family(Op::LJEQI, Op::LJLEI).map(|k| (X, k))) => {
                let r = self.get(w, a, 0);
                match (k, imm()) {
                    (0, 0) => { let j = self.asm.b_zero(w, r); self.jump(j, to); }
                    (1, 0) => { let j = self.asm.b_not_zero(w, r); self.jump(j, to); }
                    (_, v) => { self.asm.cmp_imm(w, r, v); self.jump_if(INT_CONDITIONS[k], to); }
                }
            }
            _ if let Some((p, k)) = family(Op::FJLT, Op::FJNE).map(|k| (0, k)).or(family(Op::DJLT, Op::DJNE).map(|k| (DOUBLE, k))) => {
                let (n, m) = (self.fp_get(a, 0), self.fp_get(b, 1));
                self.asm.fcmp(p, n, m);
                self.jump_if(FP_CONDITIONS[k], to);
            }
            Op::AJEQ | Op::AJNE => {
                let (n, m) = (self.get(X, a, 0), self.get(X, b, 1));
                self.asm.cmp(X, n, m);
                self.jump_if(if op == Op::AJEQ { cond::EQ } else { cond::NE }, to);
            }
            Op::AJNULL | Op::AJNNULL => {
                let r = self.get(X, a, 0);
                let j = if op == Op::AJNULL { self.asm.b_zero(X, r) } else { self.asm.b_not_zero(X, r) };
                self.jump(j, to);
                if op == Op::AJNULL { self.non_null |= self.bit(a); }
            }
            Op::JMP => if to != i + 1 { self.goto(to); },
            Op::TSWITCH => self.table_switch(x, i),
            Op::LSWITCH => {
                let table: *const i32 = x.ptr();
                let cases = std::slice::from_raw_parts(table.add(3) as *const [i32; 2], *table.add(1) as usize);
                let r = self.get(W, a, 0);
                self.binary_search(r, cases, i.wrapping_add_signed(*table.add(2) as isize), i);
            }

            Op::ARRLEN => {
                let o = self.get(X, b, 2);
                self.null_check(b, o, i);
                self.load_value(&MEMORY[3], a, o, offset_of!(Obj, len) as i32);
            }
            _ if let Some(k) = family(Op::ALD_B, Op::ALD_A) => {
                let (array, index) = self.array(x, i);
                self.asm.add_index(16, array, index, MEMORY[k].load.1);
                self.load_value(&MEMORY[k], a, 16, DATA as i32);
            }
            Op::AST_A => self.store_reference(x, i),
            _ if let Some(k) = family(Op::AST_B, Op::AST_D) => {
                let (array, index) = self.array(x, i);
                self.asm.add_index(16, array, index, MEMORY[k].store.1);
                self.store_value(&MEMORY[k], a, 16, DATA as i32);
            }
            _ if let Some(k) = family(Op::GETF_B, Op::GETF_A) => {
                let o = self.get(X, b, 2);
                self.null_check(b, o, i);
                self.load_value(&MEMORY[k], a, o, x.imm());
                if x.c & VOLATILE != 0 { self.asm.fence_loads(); }
            }
            _ if let Some(k) = family(Op::PUTF_B, Op::PUTF_A) => {
                let o = self.get(X, b, 2);
                self.null_check(b, o, i);
                if x.c & VOLATILE != 0 { self.asm.fence(); }
                if k == type_index(b'A') {
                    // Whoever sees the reference must see what was written in the object before.
                    let v = self.get(X, a, 0);
                    self.asm.add_imm(X, 16, o, x.imm() as i64);
                    self.asm.store_release(v, 16);
                } else {
                    self.store_value(&MEMORY[k], a, o, x.imm());
                }
                if x.c & VOLATILE != 0 { self.asm.fence(); }
            }
            Op::GETS | Op::PUTS => {
                let t = &MEMORY[type_index(if self.ir.fp[a] { b'D' } else { b'J' })]; // whole slots
                self.asm.mov_imm(2, x.u);
                if x.c & VOLATILE != 0 && op == Op::PUTS { self.asm.fence(); }
                if op == Op::GETS { self.load_value(t, a, 2, 0); }
                else if t.fp { self.store_value(t, a, 2, 0); }
                else { let v = self.get(X, a, 0); self.asm.store_release(v, 2); }
                if x.c & VOLATILE != 0 { if op == Op::GETS { self.asm.fence_loads(); } else { self.asm.fence(); } }
            }

            Op::NEW | Op::MKLAM => { self.allocate(x, i); result_non_null = true; }
            Op::CAST => self.check_cast(x, i),
            Op::INST => self.instance_of(x, i),
            Op::GCHK => { let r = self.get(X, a, 0); self.null_check(a, r, i); }
            Op::GETCLS => {
                let o = self.get(X, b, 2);
                self.null_check(b, o, i);
                self.asm.load(0, o, offset_of!(Obj, cls) as i32);
                self.asm.load(0, 0, offset_of!(Class, mirror) as i32);
                let j = self.asm.b_zero(X, 0); // the first time: the interpreter creates it
                self.exit(j, i);
                self.set(a, 0);
                result_non_null = true;
            }
            Op::GUARD | Op::GUARDV => {
                let o = self.get(X, a, 2);
                self.null_check(a, o, i);
                self.asm.load(1, o, offset_of!(Obj, cls) as i32);
                if op == Op::GUARDV {
                    self.asm.load(1, 1, offset_of!(Class, vt) as i32);
                    self.asm.load(1, 1, (*x.ptr::<Method>()).vidx as i32 * 8);
                }
                self.asm.mov_imm(16, x.u);
                self.asm.cmp(X, 1, 16);
                self.jump_if(cond::NE, i + b);
            }
            Op::INVS | Op::INVSP | Op::INVV | Op::INVI => self.call(x, i),
            Op::RET | Op::RETV => {
                if op == Op::RETV {
                    match self.loc(a) { Some(d) if self.ir.fp[a] => self.asm.fp2(asm::FMOV_FROM_FP, 0, d), _ => self.load(X, 0, a) }
                }
                self.asm.load(FRAME, FRAME, -8);
                self.asm.pop_lr();
                self.asm.ret();
            }
            Op::FREM | Op::DREM | Op::FCMPL | Op::FCMPG | Op::DCMPL | Op::DCMPG | Op::NEWARR | Op::CONCAT
            | Op::TYPESW => self.slow(i),
            Op::MONIN | Op::SYNCIN => self.monitor(i, true),
            Op::MONOUT | Op::SYNCOUT => self.monitor(i, false),
            // Null passes any cast.
            Op::RCAST => { let r = self.get(X, a, 0); let j = self.asm.b_not_zero(X, r); self.exit(j, i); }
            // Unresolved or rare: the interpreter does it.
            _ => { let j = self.asm.b(); self.exit(j, i); }
        }
        if let Some(d) = self.ir.def(i) {
            self.saved.clean &= !self.bit(d);
            if result_non_null { self.non_null |= self.bit(d); } else { self.non_null &= !self.bit(d); }
        }
    }
}

/// Compiles a method. Returns false, for good, if it cannot be.
pub unsafe fn compile(m: *mut Method) -> bool {
    let Some(jit) = JIT.get() else { return false };
    let method = &mut *m;
    let start = jit.asm.pos;
    let ir = (method.isclinit == 0 && method.nins <= 6000 && method.nregs <= 900).then(|| Ir::build(m));
    let Some(ir) = ir.filter(|ir| jit.asm.space() >= ir.ins.len() * 400 + 65536) else {
        method.jcode = jstub_enter;
        return false;
    };
    let len = ir.ins.len();
    let shape = Shape::of(&ir);
    let regs = Registers::allocate(&ir, &shape, &GENERAL, 2..32);
    let _writable = Writable::new();
    let saved = Saved::new(&ir);
    let mut c = Compiler { asm: &mut jit.asm, ir, regs, non_null: 0, always_non_null: 0, fixes: vec![], shape, saved };
    // `this`, unless something else reuses its register.
    if method.flags & ACC_STATIC == 0 { c.always_non_null = c.bit(0) & !c.regs.written; }

    c.asm.push_lr();
    c.reload(c.regs.live_in[0]);
    let mut labels = vec![0; len + 1];
    for i in c.shape.starts.clone() {
        if c.shape.leader[i] { c.non_null = 0; c.saved.forget(); }
        c.saved.before[i] = c.saved.clean;
        labels[i] = c.asm.pos;
        if c.shape.header[i] {
            c.asm.subs_imm(W, TICKS, 1);
            c.exit_if(cond::NEGATIVE, i);
        }
        if !c.regs.is_dead(&c.ir, i) { c.emit(i); }
    }

    let mut entries = vec![0u32; method.nins as usize + 1];
    entries[0] = start as u32;
    for (at, to) in entry_points(&c.ir, &c.shape) {
        entries[at] = c.asm.pos as u32;
        c.asm.push_lr();
        c.reload(c.regs.live_in[to]);
        c.goto(to);
    }

    // Exits, shared by all jumps leaving at the same instruction, then jump targets.
    let mut exits = vec![[None; 2]; len + 1];
    for fix in std::mem::take(&mut c.fixes) {
        match fix {
            Fix::TableEntry(at, to) => c.asm.patch64(at, c.asm.address(labels[to])),
            Fix::Jump(j, to, Target::Label) => c.asm.patch(j, labels[to]),
            Fix::Jump(j, i, target) => {
                let saved = matches!(target, Target::SavedExit);
                let at = *exits[i][saved as usize].get_or_insert_with(|| {
                    let at = c.asm.pos;
                    let body = c.ir.body[i] as usize;
                    c.saved.forget();
                    if !saved {
                        c.saved.clean = c.saved.before[i];
                        c.spill(c.regs.live_in[i]);
                        c.write_frames(body, false);
                    }
                    if let Some((plan, _)) = c.ir.plans.get(&i) {
                        c.asm.mov(X, 0, FRAME);
                        c.asm.mov_imm(1, *plan as u64);
                        c.asm.mov_imm(16, build_objects as *const () as u64);
                        c.asm.blr(16);
                    }
                    if body != 0 {
                        c.store_imm(VMR, vm_offset!(outer), m as u64);
                        c.asm.add_imm(X, FRAME, FRAME, c.ir.bodies[body].base as i64 * 8);
                    }
                    c.asm.mov_imm(0, c.ir.origin[i] as u64);
                    c.asm.b_to(jit.exit);
                    at
                });
                c.asm.patch(j, at);
            }
        }
    }
    if c.asm.too_far {
        c.asm.too_far = false;
        c.asm.pos = start;
        method.jcode = jstub_enter;
        return false;
    }
    flush_instructions(c.asm.address(start), c.asm.address(c.asm.pos));
    // Old code is never freed: frames may still return to it.
    // Other threads look at the table first.
    method.jcode = c.asm.address(start) as *mut u8;
    publish();
    (&raw mut method.jmap).write_volatile(Vec::leak(entries).as_mut_ptr());
    if vm.trace > 1 { eprintln!("[jit] {}.{} {} ins -> {} bytes ({} reg)", text((*method.cls).name), text(method.name), method.nins, c.asm.pos - start, c.regs.vreg.len()); }
    true
}

// ---- Executable memory

/// macOS maps the buffer either writable or executable, for the current thread: writable while this lives.
struct Writable;
impl Writable {
    unsafe fn new() -> Writable {
        #[cfg(target_os = "macos")]
        libc::pthread_jit_write_protect_np(0);
        Writable
    }
}
impl Drop for Writable {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        unsafe { libc::pthread_jit_write_protect_np(1); }
    }
}

/// Data and instruction caches are separate: makes the processor see new code.
unsafe fn flush_instructions(start: u64, end: u64) {
    #[cfg(target_os = "macos")]
    {
        extern "C" { fn sys_icache_invalidate(start: *mut libc::c_void, size: usize); }
        sys_icache_invalidate(start as *mut libc::c_void, (end - start) as usize);
    }
    #[cfg(not(target_os = "macos"))]
    {
        use std::arch::asm;
        let types: u64;
        asm!("mrs {}, ctr_el0", out(reg) types);
        let (instruction_line, data_line) = (4u64 << (types & 15), 4u64 << (types >> 16 & 15));
        for p in (start & !(data_line - 1)..end).step_by(data_line as usize) { asm!("dc cvau, {}", in(reg) p); }
        asm!("dsb ish");
        for p in (start & !(instruction_line - 1)..end).step_by(instruction_line as usize) { asm!("ic ivau, {}", in(reg) p); }
        asm!("dsb ish", "isb");
        // Other processors must forget instructions they read ahead.
        const SYNC_CORE: i32 = 1 << 5;
        if crate::cores::multi() { libc::syscall(libc::SYS_membarrier, SYNC_CORE, 0, 0); }
    }
}

// ---- Fixed code

unsafe fn address(offset: u32) -> *mut u8 { JIT.get().as_ref().map_or(null_mut(), |j| j.asm.address(offset as usize) as *mut u8) }
/// Address of the code for an entry of `jmap`, which holds offsets.
pub unsafe fn entry(_: *mut Method, offset: u32) -> (*mut u8, u32) { (address(offset), 0) }

/// Runs compiled code on a frame, through the code at offset 0. The result is one of `EXIT_*`.
pub unsafe fn enter(code: *mut u8, _: u32, r: *mut Val) -> i32 {
    let trampoline = std::mem::transmute::<*mut u8, extern "C" fn(*mut u8, *mut Val, *mut VM) -> i32>(address(0));
    trampoline(code, r, context())
}
pub const EXIT_INTERPRET: i32 = 0;
pub const EXIT_ENTER: i32 = 1;
pub const EXIT_RETURNED: i32 = 2;
pub const EXIT_NATIVE: i32 = 3;

/// What `enter` saves: x19 to x30, then d8 to d15, by pairs.
const SAVED: [(bool, Reg); 10] = [(false, 19), (false, 21), (false, 23), (false, 25), (false, 27), (false, 29), (true, 8), (true, 10), (true, 12), (true, 14)];

/// Returns false if executable memory is not available.
pub unsafe fn init() -> bool {
    let protection = libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC;
    #[cfg(target_os = "macos")]
    let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_JIT;
    #[cfg(not(target_os = "macos"))]
    let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
    let p = libc::mmap(null_mut(), CODE_SIZE, protection, flags, -1, 0);
    if p == libc::MAP_FAILED { return false; }
    let _writable = Writable::new();
    let mut asm = Asm::new(std::slice::from_raw_parts_mut(p as *mut u8, CODE_SIZE));
    let a = &mut asm;

    // enter(code, frame, vm)
    let saved_size = SAVED.len() as i64 * 16;
    a.add_imm(X, asm::SP, asm::SP, -saved_size);
    for (n, &(fp, r)) in SAVED.iter().enumerate() { a.pair(false, fp, r, r + 1, n as u32); }
    a.mov(X, VMR, 2);
    a.mov(X, FRAME, 1);
    a.mem(LDR_W, TICKS, VMR, vm_offset!(budget));
    a.add_imm(X, 16, asm::SP, 0);
    a.store(16, VMR, vm_offset!(sp));
    a.blr(0);
    a.store(0, VMR, vm_offset!(ret));
    a.store(FRAME, VMR, vm_offset!(r));
    a.mov_imm(0, EXIT_RETURNED as u64);
    let leave = a.pos;
    a.mem(STR_W, TICKS, VMR, vm_offset!(budget));
    for (n, &(fp, r)) in SAVED.iter().enumerate() { a.pair(true, fp, r, r + 1, n as u32); }
    a.add_imm(X, asm::SP, asm::SP, saved_size);
    a.ret();
    // Drops all native frames and returns from `enter`.
    let leave_with = |a: &mut Asm, code: i32| {
        a.store(FRAME, VMR, vm_offset!(r));
        a.load(16, VMR, vm_offset!(sp));
        a.add_imm(X, asm::SP, 16, 0);
        a.mov_imm(0, code as u64);
        a.b_to(leave);
    };

    let exit = a.pos;
    a.store(0, VMR, vm_offset!(pc));
    leave_with(a, EXIT_INTERPRET);

    jstub_enter = a.address(a.pos) as *mut u8;
    leave_with(a, EXIT_ENTER);

    jstub_native = a.address(a.pos) as *mut u8;
    a.push_lr();
    a.mem(STR_W, TICKS, VMR, vm_offset!(budget));
    a.mov(X, 0, FRAME);
    a.mov_imm(16, call_native as *const () as u64);
    a.blr(16);
    a.load(FRAME, FRAME, -8);
    let interrupted = a.b_not_zero(W, 0);
    a.load(0, VMR, vm_offset!(ret));
    a.pop_lr();
    a.ret();
    a.land(interrupted);
    leave_with(a, EXIT_NATIVE);

    flush_instructions(a.address(0), a.address(a.pos));
    #[cfg(target_os = "linux")]
    {
        const REGISTER_SYNC_CORE: i32 = 1 << 6;
        libc::syscall(libc::SYS_membarrier, REGISTER_SYNC_CORE, 0, 0);
    }
    *JIT.get() = Some(Jit { asm, exit });
    true
}
