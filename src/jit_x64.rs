//! x86-64 compiler: liveness, graph coloring, then code emission in one pass.
//!
//! rbx = Java frame, r14 = loop iterations left in the time slice, r15 = `vm`. rax, rcx, rdx, xmm0
//! and xmm1 are scratch; the others hold virtual registers. Everything lives in the Java frame across
//! calls, so compiled code can return to the interpreter at any instruction ("exit").

use crate::asm::{self, cond, group, Asm, Near, Reg, D, Q, R14, R15, RAX, RBP, RBX, RCX, RDI, RDX, RSI, RSP};
use crate::asm::{ADD, BRANCH, CMP, DOUBLE, FLOAD, FSTORE, IMUL, LEA, LOAD, SINGLE, STORE, SUB, TEST, XOR, XORPS};
use crate::class::icfind;
use crate::heap::sizeclass;
use crate::interp::slowop;
use crate::ir::{table_targets, Ir};
use crate::op::Op;
use crate::translate::NOREG;
use crate::vm::*;
use std::mem::offset_of;
use std::ptr::null_mut;

const CODE_SIZE: usize = 32 << 20;
/// Registers holding virtual registers. Floating point ones are xmm2 to xmm15.
const GENERAL: [Reg; 9] = [RSI, RDI, 8, 9, 10, 11, RBP, 12, 13];

/// Set of virtual registers, limited to the most used ones.
type Set = u128;
const MAX_CANDIDATES: usize = 128;
fn members(mut s: Set) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if s == 0 { return None; }
        let i = s.trailing_zeros() as usize;
        s &= s - 1;
        Some(i)
    })
}

struct Jit {
    asm: Asm,
    /// Shared tail of exits: returns to the interpreter, which continues at the instruction in rax.
    exit: usize,
}
static JIT: Global<Option<Jit>> = Global::new(None);

macro_rules! vm_offset { ($($f:tt)*) => { offset_of!(VM, $($f)*) as i32 }; }

// ---- Runtime calls made by compiled code. A non-zero result means: exit at this instruction.

extern "C" fn run_slow(r: *mut Val, pc: *mut Ins) -> i32 {
    unsafe {
        let allocates = matches!(crate::translate::op_of(&*pc), Op::NEW | Op::NEWARR | Op::CONCAT | Op::MKLAM | Op::MULTI);
        if allocates && vm.gcbytes > vm.gclimit { return 1; } // the interpreter will collect
        set_frame_pc(r, pc);
        vm.r = r;
        // The interpreter runs the instruction again, and throws the exception itself.
        if slowop(r, pc) != 0 { vm.exc = null_mut(); return 1; }
        0
    }
}
extern "C" fn cache_miss(r: *mut Val, pc: *mut Ins) -> i32 {
    unsafe {
        let receiver = (*r.add(*(pc.add(1) as *const u16) as usize)).a;
        let m = icfind((*pc).ptr(), (*receiver).cls);
        vm.ret.p = m.cast();
        m.is_null() as i32
    }
}
extern "C" fn call_native(r: *mut Val) -> i32 {
    unsafe {
        let Some(native) = (*frame_method(r)).func else { unreachable!() };
        vm.r = frame_prev(r);
        vm.ret = native(r);
        (!vm.exc.is_null() || vm.resched != 0) as i32
    }
}

// ---- Compilation of one method

#[derive(Clone, Copy)]
enum Target {
    Label,
    /// Leave after saving registers and frames, or when that is already done.
    Exit,
    SavedExit,
}
enum Fix { Jump(Near, usize, Target), TableEntry(usize, usize) }

struct Compiler<'a> {
    asm: &'a mut Asm,
    ir: Ir,
    /// Virtual register -> candidate number, and back.
    candidate: Vec<Option<u8>>,
    vreg: Vec<usize>,
    /// Machine register of each candidate.
    color: Vec<Option<Reg>>,
    live_in: Vec<Set>,
    live_out: Vec<Set>,
    /// Candidates that are ever written: the others never need saving.
    written: Set,
    /// Known not to be null here, and everywhere.
    non_null: Set,
    always_non_null: Set,
    fixes: Vec<Fix>,
}

/// Memory access of one element type.
struct Access { wide: bool, load: u32, store: u32, scale: u8, fp: bool }
/// Indexed like `type_index`.
const ACCESS: [Access; 8] = [
    Access { wide: D, load: asm::MOVSX8, store: asm::STORE8, scale: 0, fp: false },
    Access { wide: D, load: asm::MOVZX16, store: asm::STORE16, scale: 1, fp: false },
    Access { wide: D, load: asm::MOVSX16, store: asm::STORE16, scale: 1, fp: false },
    Access { wide: D, load: LOAD, store: STORE, scale: 2, fp: false },
    Access { wide: Q, load: LOAD, store: STORE, scale: 3, fp: false },
    Access { wide: D, load: SINGLE | FLOAD, store: SINGLE | FSTORE, scale: 2, fp: true },
    Access { wide: D, load: DOUBLE | FLOAD, store: DOUBLE | FSTORE, scale: 3, fp: true },
    Access { wide: Q, load: LOAD, store: STORE, scale: 3, fp: false },
];

impl Compiler<'_> {
    fn bit(&self, v: usize) -> Set { self.candidate[v].map_or(0, |c| 1 << c) }
    fn loc(&self, v: usize) -> Option<Reg> { self.candidate[v].and_then(|c| self.color[c as usize]) }
    fn home(&self, v: usize) -> i32 { self.ir.home[v] as i32 * 8 }

    // ---- Moving virtual registers around
    /// `op r, v`, wherever v is.
    fn with(&mut self, w: bool, op: u32, r: Reg, v: usize) {
        match self.loc(v) {
            Some(l) => self.asm.rr(w, op, r, l),
            None => self.asm.rm(w, op, r, RBX, self.home(v)),
        }
    }
    fn load(&mut self, w: bool, r: Reg, v: usize) { if self.loc(v) != Some(r) { self.with(w, LOAD, r, v); } }
    /// Register holding v, loaded into `scratch` if it is in memory.
    fn get(&mut self, w: bool, v: usize, scratch: Reg) -> Reg {
        self.loc(v).unwrap_or_else(|| { self.load(w, scratch, v); scratch })
    }
    /// Register to compute v in.
    fn dest(&self, v: usize, scratch: Reg) -> Reg { self.loc(v).unwrap_or(scratch) }
    fn set(&mut self, v: usize, r: Reg) {
        match self.loc(v) {
            None => self.asm.store(r, RBX, self.home(v)),
            Some(l) if l != r => self.asm.rr(Q, LOAD, l, r),
            _ => {}
        }
    }
    fn fp_load(&mut self, x: Reg, v: usize) {
        match self.loc(v) {
            None => self.asm.rm(D, DOUBLE | FLOAD, x, RBX, self.home(v)),
            Some(l) if l != x => self.asm.rr(D, asm::MOVAPS, x, l),
            _ => {}
        }
    }
    fn fp_get(&mut self, v: usize, scratch: Reg) -> Reg { self.loc(v).unwrap_or_else(|| { self.fp_load(scratch, v); scratch }) }
    fn fp_set(&mut self, v: usize, x: Reg) {
        match self.loc(v) {
            None => self.asm.rm(D, DOUBLE | FSTORE, x, RBX, self.home(v)),
            Some(l) if l != x => self.asm.rr(D, asm::MOVAPS, l, x),
            _ => {}
        }
    }
    /// Writes registers to their home in the frame.
    fn spill(&mut self, s: Set) {
        for c in members(s & self.written) {
            let (Some(r), v) = (self.color[c], self.vreg[c]) else { continue };
            if self.ir.fp[v] { self.asm.rm(D, DOUBLE | FSTORE, r, RBX, self.home(v)); } else { self.asm.store(r, RBX, self.home(v)); }
        }
    }
    fn reload(&mut self, s: Set) {
        for c in members(s) {
            let (Some(r), v) = (self.color[c], self.vreg[c]) else { continue };
            if self.ir.fp[v] { self.asm.rm(D, DOUBLE | FLOAD, r, RBX, self.home(v)); } else { self.asm.load(r, RBX, self.home(v)); }
        }
    }

    // ---- Leaving compiled code
    fn jump(&mut self, c: u8, to: usize) { let j = self.asm.jcc(c); self.fixes.push(Fix::Jump(j, to, Target::Label)); }
    fn goto(&mut self, to: usize) { let j = self.asm.jmp(); self.fixes.push(Fix::Jump(j, to, Target::Label)); }
    fn exit_if(&mut self, c: u8, i: usize) { let j = self.asm.jcc(c); self.fixes.push(Fix::Jump(j, i, Target::Exit)); }
    fn exit_if_saved(&mut self, c: u8, i: usize) { let j = self.asm.jcc(c); self.fixes.push(Fix::Jump(j, i, Target::SavedExit)); }

    fn frame_offset(&self, i: usize) -> i32 { self.ir.bodies[self.ir.body[i] as usize].base as i32 * 8 }
    /// Writes the headers of frames that only exist because of inlining. Clobbers rcx.
    fn write_frames(&mut self, body: usize) {
        if body == 0 { return; }
        let b = &self.ir.bodies[body];
        let (caller, call, method, offset) = (b.caller, b.call as u64, b.method as u64, b.base as i32 * 8);
        let caller_offset = self.ir.bodies[caller].base as i32 * 8;
        self.write_frames(caller);
        self.asm.store_imm(RBX, caller_offset - 16, call);
        self.asm.store_imm(RBX, offset - 24, method);
        self.asm.rm(Q, LEA, RCX, RBX, caller_offset);
        self.asm.store(RCX, RBX, offset - 8);
    }
    /// Runs an instruction in the runtime.
    fn slow(&mut self, i: usize) {
        self.spill(self.live_in[i]);
        self.write_frames(self.ir.body[i] as usize);
        self.asm.rm(Q, LEA, RDI, RBX, self.frame_offset(i));
        self.asm.mov_imm(RSI, self.ir.origin[i] as u64);
        call_runtime(self.asm, run_slow as *const () as u64);
        self.exit_if_saved(cond::NE, i);
        self.reload(self.live_out[i]);
    }
    /// Exits if v, held in r, is null.
    fn null_check(&mut self, v: usize, r: Reg, i: usize) {
        if (self.non_null | self.always_non_null) & self.bit(v) != 0 { return; }
        self.asm.rr(Q, TEST, r, r);
        self.exit_if(cond::EQ, i);
        self.non_null |= self.bit(v);
    }
    /// What exception handlers around an instruction need, in the frame.
    unsafe fn live_in_handlers(&self, i: usize) -> Set {
        let m = &*self.ir.bodies[0].method;
        let (mut origin, mut body) = (self.ir.origin[i], self.ir.body[i] as usize);
        while body != 0 { (origin, body) = (self.ir.bodies[body].call, self.ir.bodies[body].caller); }
        let pc = *m.bpc.add(origin.offset_from(m.ins) as usize);
        let handlers = slice(m.ex, m.nex).iter().enumerate().filter(|(_, e)| pc >= e.start && pc < e.end);
        handlers.fold(0, |s, (h, _)| s | self.live_in[self.ir.map[*m.ht.add(h) as usize]] & !self.bit(m.excreg as usize))
    }

    // ---- Analysis
    /// Picks candidates, computes liveness, and assigns machine registers. `starts` lists instructions
    /// without their arguments, `depth` how many loops are around each.
    unsafe fn allocate_registers(&mut self, starts: &[usize], depth: &[u8]) {
        let m = &*self.ir.bodies[0].method;
        let handler_starts: Vec<usize> = (0..m.nex as usize).map(|h| self.ir.map[*m.ht.add(h) as usize]).collect();

        // The most used virtual registers, counting eight times more per loop level.
        let mut weight = vec![0u64; self.ir.fp.len()];
        for &i in starts {
            let w = 1 << (3 * depth[i]);
            if let Some(d) = self.ir.def(i) { weight[d] += w; }
            self.ir.for_each_use(i, |v| weight[v] += w);
        }
        self.vreg = (0..weight.len()).filter(|&v| weight[v] != 0).collect();
        self.vreg.sort_by_key(|&v| std::cmp::Reverse(weight[v]));
        self.vreg.truncate(MAX_CANDIDATES);
        for (c, &v) in self.vreg.iter().enumerate() { self.candidate[v] = Some(c as u8); }

        // Per instruction (reads, writes) as sets, to iterate quickly.
        let effects: Vec<(Set, Set)> = starts.iter().map(|&i| {
            let mut used = 0;
            self.ir.for_each_use(i, |v| used |= self.bit(v));
            (used, self.ir.def(i).map_or(0, |d| self.bit(d)))
        }).collect();
        self.written = effects.iter().fold(0, |s, e| s | e.1);
        loop {
            let mut changed = false;
            for (&i, &(used, defined)) in starts.iter().zip(&effects).rev() {
                let mut s = if self.ir.op(i).falls_through() { self.live_in[self.ir.next(i)] } else { 0 };
                self.ir.for_each_target(i, |t| s |= self.live_in[t]);
                self.live_out[i] = s;
                s = s & !defined | used;
                if m.nex != 0 { s |= self.live_in_handlers(i); }
                changed |= s != self.live_in[i];
                self.live_in[i] = s;
            }
            if !changed { break; }
        }

        // Interference: a register conflicts with those live when it is written, except the source of a move.
        let count = self.vreg.len();
        let mut conflicts = vec![0 as Set; count];
        let mut same_as = vec![None; count];
        for &entry in std::iter::once(&0).chain(&handler_starts) {
            let s = self.live_in[entry];
            for c in members(s) { conflicts[c] |= s; }
        }
        if m.nex != 0 { self.written |= self.bit(m.excreg as usize); }
        for &i in starts {
            let Some(c) = self.ir.def(i).and_then(|d| self.candidate[d]) else { continue };
            let mut s = self.live_out[i];
            if self.ir.op(i) == Op::MOV {
                if let Some(source) = self.candidate[self.ir.ins[i].b as usize] {
                    s &= !(1 << source);
                    same_as[c as usize] = Some(source as usize);
                    same_as[source as usize] = Some(c as usize);
                }
            }
            conflicts[c as usize] |= s;
            for q in members(s) { conflicts[q] |= 1 << c; }
        }

        // Color by decreasing weight, the same register on both sides of a move if possible.
        self.color = vec![None; count];
        for c in 0..count {
            let fp = self.ir.fp[self.vreg[c]];
            let same_kind = |e: usize| self.ir.fp[self.vreg[e]] == fp;
            let taken = members(conflicts[c] & !(1 << c)).filter(|&e| same_kind(e)).filter_map(|e| self.color[e]).fold(0u32, |s, r| s | 1 << r);
            let free = |r: &Reg| taken >> r & 1 == 0;
            let hint = same_as[c].filter(|&e| same_kind(e)).and_then(|e| self.color[e]).filter(free);
            self.color[c] = hint.or_else(|| if fp { (2..16).find(free) } else { GENERAL.into_iter().find(free) });
        }
    }

    // ---- Emission helpers. `i` is an index in `ir.ins`, `x` the instruction there.
    fn alu(&mut self, w: bool, op: u32, x: &Ins, commutative: bool) {
        let (mut b, mut c, v) = (x.b as usize, x.c as usize, x.a as usize);
        let mut d = self.dest(v, RAX);
        if self.loc(c) == Some(d) && self.loc(b) != Some(d) { if commutative { std::mem::swap(&mut b, &mut c); } else { d = RAX; } }
        if let (ADD, Some(rb), Some(rc)) = (op, self.loc(b), self.loc(c)) {
            if rb != d { self.asm.rx(w, LEA, d, rb, rc, 0, 0); return self.set(v, d); }
        }
        self.load(w, d, b);
        self.with(w, op, d, c);
        self.set(v, d);
    }
    fn alu_imm(&mut self, w: bool, op: u8, x: &Ins) {
        let (b, v, imm) = (x.b as usize, x.a as usize, x.imm());
        let d = self.dest(v, RAX);
        match self.loc(b) {
            Some(rb) if op == group::ADD && rb != d => self.asm.rm(w, LEA, d, rb, imm),
            _ => {
                self.load(w, d, b);
                if imm == 1 && op == group::ADD { self.asm.rr(w, BRANCH, 0, d); } else { self.asm.ri(w, op, d, imm); }
            }
        }
        self.set(v, d);
    }
    fn shift(&mut self, w: bool, op: u8, x: &Ins) {
        let d = self.dest(x.a as usize, RAX);
        self.load(D, RCX, x.c as usize);
        self.load(w, d, x.b as usize);
        self.asm.rr(w, asm::SHIFT_CL, op, d);
        self.set(x.a as usize, d);
    }
    fn shift_imm(&mut self, w: bool, op: u8, x: &Ins) {
        let d = self.dest(x.a as usize, RAX);
        self.load(w, d, x.b as usize);
        self.asm.shift(w, op, d, x.imm() as u8 & if w { 63 } else { 31 });
        self.set(x.a as usize, d);
    }
    fn multiply_imm(&mut self, w: bool, x: &Ins) {
        let (b, imm) = (x.b as usize, x.imm());
        let d = self.dest(x.a as usize, RAX);
        if imm > 0 && imm & (imm - 1) == 0 {
            self.load(w, d, b);
            self.asm.shift(w, group::SHL, d, imm.trailing_zeros() as u8);
        } else {
            self.with(w, asm::IMUL_IMM, d, b);
            self.asm.imm32(imm);
        }
        self.set(x.a as usize, d);
    }
    fn divide(&mut self, w: bool, remainder: bool, x: &Ins, i: usize) {
        self.load(w, RCX, x.c as usize);
        self.asm.rr(w, TEST, RCX, RCX);
        self.exit_if(cond::EQ, i);
        self.divide_by_rcx(w, remainder, x);
    }
    fn divide_imm(&mut self, w: bool, remainder: bool, x: &Ins) {
        let (b, by) = (x.b as usize, x.imm());
        if w || by < 2 {
            self.asm.mov_imm(RCX, by as i64 as u64);
            return self.divide_by_rcx(w, remainder, x);
        }
        // Multiply by the inverse, rounded up, then add one to negative quotients.
        let log = 32 - (by - 1).leading_zeros();
        self.with(Q, asm::MOVSXD, RAX, b);
        self.asm.mov_imm(RCX, (1u64 << (31 + log)) / by as u64 + 1);
        self.asm.rr(Q, IMUL, RAX, RCX);
        self.asm.shift(Q, group::SAR, RAX, 31 + log as u8);
        self.load(D, RCX, b);
        self.asm.shift(D, group::SHR, RCX, 31);
        self.asm.rr(D, ADD, RAX, RCX);
        if !remainder { return self.set(x.a as usize, RAX); }
        self.asm.rr(D, asm::IMUL_IMM, RAX, RAX);
        self.asm.imm32(by);
        self.load(D, RCX, b);
        self.asm.rr(D, SUB, RCX, RAX);
        self.set(x.a as usize, RCX);
    }
    fn divide_by_rcx(&mut self, w: bool, remainder: bool, x: &Ins) {
        self.load(w, RAX, x.b as usize);
        // idiv traps on MIN / -1, so -1 is apart.
        self.asm.ri(w, group::CMP, RCX, -1);
        let minus_one = self.asm.jcc_short(cond::EQ);
        if w { self.asm.byte(0x48); }
        self.asm.byte(0x99); // cdq, cqo
        self.asm.rr(w, asm::UNARY, 7, RCX);
        let end = self.asm.jmp_short();
        self.asm.land_short(minus_one);
        if remainder { self.asm.rr(D, XOR, RDX, RDX); } else { self.asm.rr(w, asm::UNARY, 3, RAX); }
        self.asm.land_short(end);
        self.set(x.a as usize, if remainder { RDX } else { RAX });
    }
    fn fp_alu(&mut self, op: u32, x: &Ins, commutative: bool) {
        let (mut b, mut c) = (x.b as usize, x.c as usize);
        let mut d = self.dest(x.a as usize, 0);
        if self.loc(c) == Some(d) && self.loc(b) != Some(d) { if commutative { std::mem::swap(&mut b, &mut c); } else { d = 0; } }
        self.fp_load(d, b);
        self.with(D, op, d, c);
        self.fp_set(x.a as usize, d);
    }
    /// `k`: < !< <= !<= == !=. The first four compare the other way round, so that "above" excludes NaN.
    fn fp_jump(&mut self, precision: u32, k: usize, x: &Ins, to: usize) {
        let (a, b) = if k < 4 { (x.b, x.a) } else { (x.a, x.b) };
        let r = self.fp_get(a as usize, 0);
        self.with(D, precision | asm::UCOMISS, r, b as usize);
        match k {
            4 => { let unordered = self.asm.jcc_short(cond::PARITY); self.jump(cond::EQ, to); self.asm.land_short(unordered); }
            5 => { self.jump(cond::PARITY, to); self.jump(cond::NE, to); }
            _ => self.jump([cond::ABOVE, cond::BELOW_EQ, cond::ABOVE_EQ, cond::BELOW][k], to),
        }
    }
    /// cvtt gives MIN when out of range: the runtime sorts that out.
    fn fp_to_int(&mut self, w: bool, precision: u32, x: &Ins, i: usize) {
        self.with(w, precision | asm::TO_INT, RAX, x.b as usize);
        if w { self.asm.mov_imm(RCX, 1 << 63); self.asm.rr(Q, CMP, RAX, RCX); } else { self.asm.ri(D, group::CMP, RAX, i32::MIN); }
        let fine = self.asm.jcc(cond::NE);
        self.slow(i);
        let end = self.asm.jmp();
        self.asm.land(fine);
        self.set(x.a as usize, RAX);
        self.asm.land(end);
    }
    /// Checks an array access, and returns the register of the array.
    fn array(&mut self, x: &Ins, i: usize) -> Reg {
        let a = self.get(Q, x.b as usize, RDX);
        self.null_check(x.b as usize, a, i);
        let index = self.get(D, x.c as usize, RCX);
        self.asm.rm(D, CMP, index, a, offset_of!(Obj, len) as i32);
        self.exit_if(cond::ABOVE_EQ, i);
        a
    }
    /// Destination of a load, and its value once loaded.
    fn load_dest(&self, t: &Access, v: usize) -> Reg { self.dest(v, if t.fp { 0 } else { RAX }) }
    fn loaded(&mut self, t: &Access, v: usize, r: Reg) { if t.fp { self.fp_set(v, r) } else { self.set(v, r) } }
    fn store_value(&mut self, t: &Access, v: usize) -> Reg { if t.fp { self.fp_get(v, 0) } else { self.get(Q, v, RAX) } }

    unsafe fn store_reference(&mut self, x: &Ins, i: usize) {
        let array = self.array(x, i);
        let v = self.get(Q, x.a as usize, RAX);
        // Fine without a subclass check: null, the exact class, and Object[].
        self.asm.rr(Q, TEST, v, v);
        let null = self.asm.jcc_short(cond::EQ);
        self.asm.load(RCX, array, offset_of!(Obj, cls) as i32);
        self.asm.load(RCX, RCX, offset_of!(Class, elem) as i32);
        self.asm.rm(Q, CMP, RCX, v, offset_of!(Obj, cls) as i32);
        let exact = self.asm.jcc_short(cond::EQ);
        let any = i32::try_from(vm.object as i64).ok().map(|object| { self.asm.ri(Q, group::CMP, RCX, object); self.asm.jcc_short(cond::EQ) });
        let slow = self.asm.jmp();
        for j in [Some(null), Some(exact), any].into_iter().flatten() { self.asm.land_short(j); }
        self.load(D, RCX, x.c as usize);
        self.asm.rx(Q, STORE, v, array, RCX, 3, DATA as i8);
        let done = self.asm.jmp();
        self.asm.land(slow);
        self.slow(i);
        self.asm.land(done);
    }
    /// Bump allocation; the runtime takes over when the run is full.
    unsafe fn allocate(&mut self, x: &Ins, i: usize) {
        let k: *mut Class = x.ptr();
        if let Some((class, size)) = sizeclass((*k).isize) {
            let run = vm_offset!(run) + (class * size_of::<Run>()) as i32;
            self.asm.load(RAX, R15, run + offset_of!(Run, cur) as i32);
            self.asm.rm(Q, LEA, RCX, RAX, size as i32);
            self.asm.rm(Q, CMP, RCX, R15, run + offset_of!(Run, end) as i32);
            let full = self.asm.jcc(cond::ABOVE);
            self.asm.store(RCX, R15, run + offset_of!(Run, cur) as i32);
            self.asm.store_imm(RAX, offset_of!(Obj, cls) as i32, k as u64);
            self.asm.rm(D, LOAD, RCX, R15, vm_offset!(epoch));
            self.asm.rm(D, STORE, RCX, RAX, offset_of!(Obj, lw) as i32);
            self.set(x.a as usize, RAX);
            let end = self.asm.jmp();
            self.asm.land(full);
            self.slow(i);
            self.asm.land(end);
        } else {
            self.slow(i);
        }
    }
    /// Offset of the entry of `k` in the `supers` table of its subclasses, if it has one.
    unsafe fn supers_offset(k: *mut Class) -> Option<i32> {
        let k = &*k;
        (k.flags & ACC_INTERFACE == 0 && k.elem.is_null() && k.depth < 8).then(|| offset_of!(Class, supers) as i32 + 8 * k.depth)
    }
    unsafe fn check_cast(&mut self, x: &Ins, i: usize) {
        let o = self.get(Q, x.a as usize, RDX);
        self.asm.rr(Q, TEST, o, o);
        let mut fine = vec![self.asm.jcc(cond::EQ)];
        self.asm.load(RCX, o, offset_of!(Obj, cls) as i32);
        self.asm.mov_imm(RAX, x.u);
        self.asm.rr(Q, CMP, RCX, RAX);
        fine.push(self.asm.jcc(cond::EQ));
        if let Some(offset) = Self::supers_offset(x.ptr()) {
            self.asm.rm(Q, CMP, RAX, RCX, offset);
            fine.push(self.asm.jcc(cond::EQ));
        }
        self.slow(i);
        for j in fine { self.asm.land(j); }
    }
    unsafe fn instance_of(&mut self, x: &Ins, i: usize) {
        let Some(offset) = Self::supers_offset(x.ptr()) else { return self.slow(i) };
        let o = self.get(Q, x.b as usize, RDX);
        self.asm.rr(Q, TEST, o, o);
        let null = self.asm.jcc_short(cond::EQ);
        self.asm.load(RCX, o, offset_of!(Obj, cls) as i32);
        self.asm.mov_imm(RAX, x.u);
        self.asm.rm(Q, CMP, RAX, RCX, offset);
        self.set_condition(cond::EQ, RAX);
        let end = self.asm.jmp_short();
        self.asm.land_short(null);
        self.asm.rr(D, XOR, RAX, RAX);
        self.asm.land_short(end);
        self.set(x.a as usize, RAX);
    }
    /// r = 1 if the condition holds, else 0.
    fn set_condition(&mut self, c: u8, r: Reg) {
        self.asm.rr(D, asm::SETCC + c as u32, 0, r);
        self.asm.rr(D, asm::MOVZX8, r, r);
    }

    /// Table of addresses, right after the jump that reads it.
    unsafe fn table_switch(&mut self, x: &Ins, i: usize) {
        let low = *x.ptr::<i32>();
        let mut targets = table_targets(x).map(|t| i.wrapping_add_signed(*t as isize));
        let Some(default) = targets.next() else { unreachable!() };
        let targets: Vec<usize> = targets.collect();
        self.load(D, RCX, x.a as usize);
        if low != 0 { self.asm.ri(D, group::SUB, RCX, low); }
        self.asm.ri(D, group::CMP, RCX, targets.len() as i32);
        self.jump(cond::ABOVE_EQ, default);
        let address = self.asm.mov_imm64(RAX, 0);
        self.asm.rx(D, BRANCH, 4, RAX, RCX, 3, 0);
        self.asm.align(8, 0xCC);
        self.asm.patch64(address, self.asm.address(self.asm.pos));
        for t in targets {
            self.fixes.push(Fix::TableEntry(self.asm.pos, t));
            self.asm.bytes(&[0; 8]);
        }
    }
    fn binary_search(&mut self, r: Reg, cases: &[[i32; 2]], default: usize, i: usize) {
        if cases.is_empty() { return self.goto(default); }
        let middle = (cases.len() - 1) / 2;
        let [key, to] = cases[middle];
        self.asm.ri(D, group::CMP, r, key);
        self.jump(cond::EQ, i.wrapping_add_signed(to as isize));
        if cases.len() == 1 { return self.goto(default); }
        let greater = self.asm.jcc(cond::GT);
        self.binary_search(r, &cases[..middle], default, i);
        self.asm.land(greater);
        self.binary_search(r, &cases[middle + 1..], default, i);
    }

    /// Java calls use the native stack only for return addresses. Arguments go straight to the new frame,
    /// and every register is saved by the caller.
    unsafe fn call(&mut self, x: &Ins, i: usize) {
        let op = self.ir.op(i);
        let args: Vec<usize> = self.ir.args(i).iter().map(|&r| r as usize).collect();
        let body = self.ir.body[i] as usize;
        let frame = self.frame_offset(i);
        let callee = self.ir.frame_after(body) as i32 * 8;
        let result = (x.a != NOREG).then_some(x.a as usize);
        let live = self.live_out[i] & !result.map_or(0, |v| self.bit(v));
        if op != Op::INVS { let o = self.get(Q, args[0], RAX); self.null_check(args[0], o, i); }
        self.asm.rm(Q, LEA, RDX, RBX, callee);
        self.asm.rm(Q, CMP, RDX, R15, vm_offset!(limit));
        self.exit_if(cond::ABOVE, i);
        self.write_frames(body);
        // An interface call may exit half way, and then needs everything.
        let saved = if op == Op::INVI { self.live_in[i] } else { live | self.live_in_handlers(i) };
        self.spill(saved);
        for (n, &v) in args.iter().enumerate() {
            let slot = callee + n as i32 * 8;
            match self.loc(v) {
                Some(r) if self.ir.fp[v] => self.asm.rm(D, DOUBLE | FSTORE, r, RBX, slot),
                _ => { let r = self.get(Q, v, RCX); self.asm.store(r, RBX, slot); }
            }
        }
        // rax = method
        match op {
            Op::INVV => {
                let o = self.get(Q, args[0], RAX);
                self.asm.load(RAX, o, offset_of!(Obj, cls) as i32);
                self.asm.load(RAX, RAX, offset_of!(Class, vt) as i32);
                self.asm.load(RAX, RAX, (*x.ptr::<Method>()).vidx as i32 * 8);
            }
            Op::INVI => {
                let o = self.get(Q, args[0], RAX);
                self.asm.load(RCX, o, offset_of!(Obj, cls) as i32);
                self.asm.mov_imm(RDX, x.u);
                let seen = (*x.ptr::<ICall>()).n.clamp(1, 4) as i32;
                let found: Vec<_> = (0..seen).map(|n| {
                    let entry = offset_of!(ICall, e) as i32 + n * size_of::<ICallEntry>() as i32;
                    self.asm.load(RAX, RDX, entry + offset_of!(ICallEntry, m) as i32);
                    self.asm.rm(Q, CMP, RCX, RDX, entry + offset_of!(ICallEntry, k) as i32);
                    self.asm.jcc_short(cond::EQ)
                }).collect();
                self.asm.rm(Q, LEA, RDI, RBX, frame);
                self.asm.mov_imm(RSI, self.ir.origin[i] as u64);
                call_runtime(self.asm, cache_miss as *const () as u64);
                self.exit_if_saved(cond::NE, i);
                self.asm.load(RAX, R15, vm_offset!(ret));
                for j in found { self.asm.land_short(j); }
            }
            _ => self.asm.mov_imm(RAX, x.u),
        }
        // Frame headers, then the call.
        self.asm.store_imm(RBX, frame - 16, self.ir.origin[i] as u64);
        if frame != 0 {
            self.asm.rm(Q, LEA, RCX, RBX, frame);
            self.asm.store(RCX, RBX, callee - 8);
        } else {
            self.asm.store(RBX, RBX, callee - 8);
        }
        self.asm.store(RAX, RBX, callee - 24);
        self.asm.ri(Q, group::ADD, RBX, callee);
        self.asm.rm(D, BRANCH, 2, RAX, offset_of!(Method, jcode) as i32);
        if frame != 0 { self.asm.ri(Q, group::SUB, RBX, frame); }
        self.reload(live);
        if let Some(v) = result {
            if self.candidate[v].is_some() && self.live_out[i] & self.bit(v) == 0 { return; }
            match self.loc(v) {
                Some(r) if self.ir.fp[v] => self.asm.rr(Q, asm::MOVQ_TO_XMM, r, RAX),
                _ => self.set(v, RAX),
            }
        }
    }

    unsafe fn emit(&mut self, i: usize) {
        use group as g;
        let x = &self.ir.ins[i].clone();
        let op = self.ir.op(i);
        let (a, b, c) = (x.a as usize, x.b as usize, x.c as usize);
        let to = i.wrapping_add_signed(x.target() as isize);
        const INT_CONDITIONS: [u8; 6] = [cond::EQ, cond::NE, cond::LT, cond::GE, cond::GT, cond::LE];
        let family = |first: Op, last: Op| op.within(first, last);
        let mut result_non_null = false;
        match op {
            Op::NOP => {}
            Op::MOV => {
                if self.ir.fp[a] {
                    match self.loc(a) { Some(r) => self.fp_load(r, b), None => { let r = self.fp_get(b, 0); self.fp_set(a, r); } }
                } else {
                    let r = self.get(Q, b, self.dest(a, RAX));
                    self.set(a, r);
                }
                result_non_null = self.non_null & self.bit(b) != 0;
            }
            Op::LDC => match self.loc(a) {
                Some(r) if self.ir.fp[a] => {
                    if x.u == 0 { self.asm.rr(D, XORPS, r, r); } else { self.asm.mov_imm(RAX, x.u); self.asm.rr(Q, asm::MOVQ_TO_XMM, r, RAX); }
                }
                _ => { let r = self.dest(a, RAX); self.asm.mov_imm(r, x.u); self.set(a, r); }
            },

            Op::IADD => self.alu(D, ADD, x, true), Op::LADD => self.alu(Q, ADD, x, true),
            Op::ISUB => self.alu(D, SUB, x, false), Op::LSUB => self.alu(Q, SUB, x, false),
            Op::IMUL => self.alu(D, IMUL, x, true), Op::LMUL => self.alu(Q, IMUL, x, true),
            Op::IAND => self.alu(D, asm::AND, x, true), Op::LAND => self.alu(Q, asm::AND, x, true),
            Op::IOR => self.alu(D, asm::OR, x, true), Op::LOR => self.alu(Q, asm::OR, x, true),
            Op::IXOR => self.alu(D, XOR, x, true), Op::LXOR => self.alu(Q, XOR, x, true),
            Op::IADDI => self.alu_imm(D, g::ADD, x), Op::LADDI => self.alu_imm(Q, g::ADD, x),
            Op::ISUBI => self.alu_imm(D, g::SUB, x), Op::LSUBI => self.alu_imm(Q, g::SUB, x),
            Op::IANDI => self.alu_imm(D, g::AND, x), Op::LANDI => self.alu_imm(Q, g::AND, x),
            Op::IORI => self.alu_imm(D, g::OR, x), Op::LORI => self.alu_imm(Q, g::OR, x),
            Op::IXORI => self.alu_imm(D, g::XOR, x), Op::LXORI => self.alu_imm(Q, g::XOR, x),
            Op::IMULI => self.multiply_imm(D, x), Op::LMULI => self.multiply_imm(Q, x),
            Op::ISHL => self.shift(D, g::SHL, x), Op::ISHR => self.shift(D, g::SAR, x), Op::IUSHR => self.shift(D, g::SHR, x),
            Op::LSHL => self.shift(Q, g::SHL, x), Op::LSHR => self.shift(Q, g::SAR, x), Op::LUSHR => self.shift(Q, g::SHR, x),
            Op::ISHLI => self.shift_imm(D, g::SHL, x), Op::ISHRI => self.shift_imm(D, g::SAR, x), Op::IUSHRI => self.shift_imm(D, g::SHR, x),
            Op::LSHLI => self.shift_imm(Q, g::SHL, x), Op::LSHRI => self.shift_imm(Q, g::SAR, x), Op::LUSHRI => self.shift_imm(Q, g::SHR, x),
            Op::IDIV | Op::IREM => self.divide(D, op == Op::IREM, x, i),
            Op::LDIV | Op::LREM => self.divide(Q, op == Op::LREM, x, i),
            Op::IDIVI | Op::IREMI => self.divide_imm(D, op == Op::IREMI, x),
            Op::LDIVI | Op::LREMI => self.divide_imm(Q, op == Op::LREMI, x),

            Op::FADD => self.fp_alu(SINGLE | asm::FADD, x, true), Op::DADD => self.fp_alu(DOUBLE | asm::FADD, x, true),
            Op::FSUB => self.fp_alu(SINGLE | asm::FSUB, x, false), Op::DSUB => self.fp_alu(DOUBLE | asm::FSUB, x, false),
            Op::FMUL => self.fp_alu(SINGLE | asm::FMUL, x, true), Op::DMUL => self.fp_alu(DOUBLE | asm::FMUL, x, true),
            Op::FDIV => self.fp_alu(SINGLE | asm::FDIV, x, false), Op::DDIV => self.fp_alu(DOUBLE | asm::FDIV, x, false),
            Op::INEG | Op::LNEG => {
                let (w, d) = (op == Op::LNEG, self.dest(a, RAX));
                self.load(w, d, b);
                self.asm.rr(w, asm::UNARY, 3, d);
                self.set(a, d);
            }
            Op::FNEG | Op::DNEG => {
                let d = self.dest(a, 0);
                self.asm.mov_imm(RAX, if op == Op::FNEG { 1 << 31 } else { 1 << 63 });
                self.asm.rr(Q, asm::MOVQ_TO_XMM, 1, RAX);
                self.fp_load(d, b);
                self.asm.rr(D, XORPS, d, 1);
                self.fp_set(a, d);
            }
            Op::I2L | Op::L2I | Op::I2B | Op::I2C | Op::I2S => {
                let (w, code) = match op { Op::I2L => (Q, asm::MOVSXD), Op::L2I => (D, LOAD), Op::I2B => (D, asm::MOVSX8), Op::I2C => (D, asm::MOVZX16), _ => (D, asm::MOVSX16) };
                let d = self.dest(a, RAX);
                self.with(w, code, d, b);
                self.set(a, d);
            }
            Op::I2F | Op::I2D | Op::L2F | Op::L2D => {
                let d = self.dest(a, 0);
                self.asm.rr(D, XORPS, d, d); // breaks the dependency on the old value
                let precision = if matches!(op, Op::I2F | Op::L2F) { SINGLE } else { DOUBLE };
                self.with(matches!(op, Op::L2F | Op::L2D), precision | asm::FROM_INT, d, b);
                self.fp_set(a, d);
            }
            Op::F2D | Op::D2F | Op::DSQRT => {
                let code = match op { Op::F2D => SINGLE | asm::FCONVERT, Op::D2F => DOUBLE | asm::FCONVERT, _ => DOUBLE | asm::SQRT };
                let d = self.dest(a, 0);
                self.with(D, code, d, b);
                self.fp_set(a, d);
            }
            Op::F2I => self.fp_to_int(D, SINGLE, x, i), Op::D2I => self.fp_to_int(D, DOUBLE, x, i),
            Op::F2L => self.fp_to_int(Q, SINGLE, x, i), Op::D2L => self.fp_to_int(Q, DOUBLE, x, i),
            Op::LCMP => {
                let r = self.get(Q, b, RAX);
                self.with(Q, CMP, r, c);
                self.asm.rr(D, asm::SETCC + cond::GT as u32, 0, RAX);
                self.asm.rr(D, asm::SETCC + cond::LT as u32, 0, RCX);
                self.asm.rr(D, asm::MOVZX8, RAX, RAX);
                self.asm.rr(D, asm::MOVZX8, RCX, RCX);
                self.asm.rr(D, SUB, RAX, RCX);
                self.set(a, RAX);
            }

            _ if let Some((w, k)) = family(Op::IJEQ, Op::IJLE).map(|k| (D, k)).or(family(Op::LJEQ, Op::LJLE).map(|k| (Q, k))) => {
                let r = self.get(w, a, RAX);
                self.with(w, CMP, r, b);
                self.jump(INT_CONDITIONS[k], to);
            }
            _ if let Some((w, k)) = family(Op::IJEQI, Op::IJLEI).map(|k| (D, k)).or(family(Op::LJEQI, Op::LJLEI).map(|k| (Q, k))) => {
                let r = self.get(w, a, RAX);
                if x.imm() != 0 { self.asm.ri(w, g::CMP, r, x.imm()); } else { self.asm.rr(w, TEST, r, r); }
                self.jump(INT_CONDITIONS[k], to);
            }
            _ if let Some(k) = family(Op::FJLT, Op::FJNE) => self.fp_jump(0, k, x, to),
            _ if let Some(k) = family(Op::DJLT, Op::DJNE) => self.fp_jump(0x66_0000, k, x, to),
            Op::AJEQ | Op::AJNE => {
                let r = self.get(Q, a, RAX);
                self.with(Q, CMP, r, b);
                self.jump(if op == Op::AJEQ { cond::EQ } else { cond::NE }, to);
            }
            Op::AJNULL | Op::AJNNULL => {
                let r = self.get(Q, a, RAX);
                self.asm.rr(Q, TEST, r, r);
                self.jump(if op == Op::AJNULL { cond::EQ } else { cond::NE }, to);
                if op == Op::AJNULL { self.non_null |= self.bit(a); }
            }
            Op::JMP => if to != i + 1 { self.goto(to); },
            Op::TSWITCH => self.table_switch(x, i),
            Op::LSWITCH => {
                let table: *const i32 = x.ptr();
                let cases = std::slice::from_raw_parts(table.add(3) as *const [i32; 2], *table.add(1) as usize);
                let r = self.get(D, a, RAX);
                self.binary_search(r, cases, i.wrapping_add_signed(*table.add(2) as isize), i);
            }

            Op::ARRLEN => {
                let o = self.get(Q, b, RDX);
                self.null_check(b, o, i);
                let d = self.dest(a, RAX);
                self.asm.rm(D, LOAD, d, o, offset_of!(Obj, len) as i32);
                self.set(a, d);
            }
            _ if let Some(k) = family(Op::ALD_B, Op::ALD_A) => {
                let t = &ACCESS[k];
                let array = self.array(x, i);
                self.load(D, RCX, c);
                let d = self.load_dest(t, a);
                self.asm.rx(t.wide, t.load, d, array, RCX, t.scale, DATA as i8);
                self.loaded(t, a, d);
            }
            Op::AST_A => self.store_reference(x, i),
            _ if let Some(k) = family(Op::AST_B, Op::AST_D) => {
                let t = &ACCESS[k];
                let array = self.array(x, i);
                self.load(D, RCX, c);
                let v = self.store_value(t, a);
                self.asm.rx(t.wide, t.store, v, array, RCX, t.scale, DATA as i8);
            }
            _ if let Some(k) = family(Op::GETF_B, Op::GETF_A) => {
                let t = &ACCESS[k];
                let o = self.get(Q, b, RDX);
                self.null_check(b, o, i);
                let d = self.load_dest(t, a);
                self.asm.rm(t.wide, t.load, d, o, x.imm());
                self.loaded(t, a, d);
            }
            _ if let Some(k) = family(Op::PUTF_B, Op::PUTF_A) => {
                let t = &ACCESS[k];
                let o = self.get(Q, b, RDX);
                self.null_check(b, o, i);
                let v = self.store_value(t, a);
                self.asm.rm(t.wide, t.store, v, o, x.imm());
            }
            Op::GETS | Op::PUTS => {
                let t = &ACCESS[type_index(if self.ir.fp[a] { b'D' } else { b'J' })]; // whole slots
                self.asm.mov_imm(RDX, x.u);
                if op == Op::GETS {
                    let d = self.load_dest(t, a);
                    self.asm.rm(t.wide, t.load, d, RDX, 0);
                    self.loaded(t, a, d);
                } else {
                    let v = self.store_value(t, a);
                    self.asm.rm(t.wide, t.store, v, RDX, 0);
                }
            }

            Op::NEW => { self.allocate(x, i); result_non_null = true; }
            Op::CAST => self.check_cast(x, i),
            Op::INST => self.instance_of(x, i),
            Op::GCHK => { let r = self.get(Q, a, RAX); self.null_check(a, r, i); }
            Op::GUARD => {
                let o = self.get(Q, a, RDX);
                self.null_check(a, o, i);
                self.asm.mov_imm(RAX, x.u);
                self.asm.rm(Q, CMP, RAX, o, offset_of!(Obj, cls) as i32);
                self.jump(cond::NE, i + b);
            }
            Op::GUARDV => {
                let o = self.get(Q, a, RDX);
                self.null_check(a, o, i);
                self.asm.load(RCX, o, offset_of!(Obj, cls) as i32);
                self.asm.load(RCX, RCX, offset_of!(Class, vt) as i32);
                self.asm.mov_imm(RAX, x.u);
                self.asm.rm(Q, CMP, RAX, RCX, (*x.ptr::<Method>()).vidx as i32 * 8);
                self.jump(cond::NE, i + b);
            }
            Op::INVS | Op::INVSP | Op::INVV | Op::INVI => self.call(x, i),
            Op::RET | Op::RETV => {
                if op == Op::RETV {
                    match self.loc(a) { Some(r) if self.ir.fp[a] => self.asm.rr(Q, asm::MOVQ_FROM_XMM, r, RAX), _ => self.load(Q, RAX, a) }
                }
                self.asm.load(RBX, RBX, -8);
                self.asm.ret();
            }
            Op::FREM | Op::DREM | Op::FCMPL | Op::FCMPG | Op::DCMPL | Op::DCMPG | Op::NEWARR | Op::CONCAT | Op::MKLAM
            | Op::MONIN | Op::MONOUT | Op::SYNCIN | Op::SYNCOUT | Op::TYPESW => self.slow(i),
            // Null passes any cast.
            Op::RCAST => { let r = self.get(Q, a, RAX); self.asm.rr(Q, TEST, r, r); self.exit_if(cond::NE, i); }
            // Unresolved or rare: the interpreter does it.
            _ => { let j = self.asm.jmp(); self.fixes.push(Fix::Jump(j, i, Target::Exit)); }
        }
        if let Some(d) = self.ir.def(i) {
            if result_non_null { self.non_null |= self.bit(d); } else { self.non_null &= !self.bit(d); }
        }
    }

    /// Writes nothing but a register that is not read afterwards.
    fn is_dead(&self, i: usize) -> bool {
        let op = self.ir.op(i);
        let pure = matches!(op, Op::MOV | Op::LDC | Op::I2L) || op.within(Op::IADDI, Op::ISUBI).is_some();
        pure && self.candidate[self.ir.ins[i].a as usize].is_some() && self.live_out[i] & self.bit(self.ir.ins[i].a as usize) == 0
    }
}

/// Compiles a method. Returns false, for good, if it cannot be.
pub unsafe fn compile(m: *mut Method) -> bool {
    let Some(jit) = JIT.get() else { return false };
    let method = &mut *m;
    let start = jit.asm.pos;
    let ir = (method.isclinit == 0 && method.nins <= 6000 && method.nregs <= 900).then(|| Ir::build(m));
    let Some(ir) = ir.filter(|ir| jit.asm.space() >= ir.ins.len() * 260 + 65536) else {
        method.jcode = jstub_enter;
        return false;
    };
    let len = ir.ins.len();

    // Block starts, loop headers and loop depth.
    let starts: Vec<usize> = std::iter::successors(Some(0), |&i| Some(ir.next(i)).filter(|&n| n < len)).collect();
    let (mut leader, mut header, mut depth) = (vec![false; len + 1], vec![false; len + 1], vec![0u8; len + 1]);
    for &i in &starts {
        ir.for_each_target(i, |t| {
            leader[t] = true;
            if t <= i {
                header[t] = true;
                for d in &mut depth[t..=i] { *d = (*d + 1).min(6); }
            }
        });
    }
    for h in 0..method.nex as usize { leader[ir.map[*method.ht.add(h) as usize]] = true; }

    let regs = ir.fp.len();
    let mut c = Compiler {
        asm: &mut jit.asm, ir, candidate: vec![None; regs], vreg: vec![], color: vec![], live_in: vec![0; len + 1], live_out: vec![0; len + 1],
        written: 0, non_null: 0, always_non_null: 0, fixes: vec![],
    };
    c.allocate_registers(&starts, &depth);
    // `this`, unless something else reuses its register.
    if method.flags & ACC_STATIC == 0 { c.always_non_null = c.bit(0) & !c.written; }

    c.reload(c.live_in[0]);
    let mut labels = vec![0; len + 1];
    for &i in &starts {
        if leader[i] { c.non_null = 0; }
        if header[i] { c.asm.align(16, 0x90); }
        labels[i] = c.asm.pos;
        if header[i] {
            c.asm.ri(D, group::SUB, R14, 1);
            c.exit_if(cond::SIGN, i);
        }
        if !c.is_dead(i) { c.emit(i); }
    }

    // Ways in from the interpreter: start, loop headers, and after calls.
    let mut entries = vec![0u32; method.nins as usize + 1];
    entries[0] = start as u32;
    let mut i = 0;
    while i < method.nins as usize {
        let x = &*method.ins.add(i);
        let op = crate::translate::op_of(x);
        let next = i + 1 + if op.has_args() { x.c as usize } else { 0 };
        let at = if op.within(Op::INVS, Op::INVI).is_some() { Some(next) } else { Some(i).filter(|&i| header[c.ir.map[i]] && c.ir.body[c.ir.map[i]] == 0) };
        if let Some(at) = at.filter(|&at| entries[at] == 0) {
            entries[at] = c.asm.pos as u32;
            let to = c.ir.map[at];
            c.reload(c.live_in[to]);
            c.goto(to);
        }
        i = next;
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
                    if !saved {
                        c.spill(c.live_in[i]);
                        c.write_frames(body);
                    }
                    if body != 0 {
                        c.asm.store_imm(R15, vm_offset!(outer), m as u64);
                        c.asm.ri(Q, group::ADD, RBX, c.ir.bodies[body].base as i32 * 8);
                    }
                    c.asm.mov_imm(RAX, c.ir.origin[i] as u64);
                    c.asm.jmp_to(jit.exit);
                    at
                });
                c.asm.patch(j, at);
            }
        }
    }
    // Old code is never freed: frames may still return to it.
    method.jmap = Vec::leak(entries).as_mut_ptr();
    method.jcode = c.asm.address(start) as *mut u8;
    if vm.trace > 1 { eprintln!("[jit] {}.{} {} ins -> {} bytes ({} reg)", text((*method.cls).name), text(method.name), method.nins, c.asm.pos - start, c.vreg.len()); }
    true
}

// ---- Fixed code

/// Calls a C function, on an aligned stack. Sets flags from its result.
fn call_runtime(a: &mut Asm, function: u64) {
    a.store(RSP, R15, vm_offset!(jsp));
    a.ri(Q, group::AND, RSP, -16);
    a.mov_imm(RAX, function);
    a.rr(D, BRANCH, 2, RAX);
    a.load(RSP, R15, vm_offset!(jsp));
    a.rr(D, TEST, RAX, RAX);
}

unsafe fn address(offset: u32) -> *mut u8 { JIT.get().as_ref().map_or(null_mut(), |j| j.asm.address(offset as usize) as *mut u8) }
/// Address of the code for an entry of `jmap`, which holds offsets.
pub unsafe fn entry(_: *mut Method, offset: u32) -> (*mut u8, u32) { (address(offset), 0) }

/// Runs compiled code on a frame, through the code at offset 0. The result is one of `EXIT_*`.
pub unsafe fn enter(code: *mut u8, _: u32, r: *mut Val) -> i32 {
    let trampoline = std::mem::transmute::<*mut u8, extern "C" fn(*mut u8, *mut Val, *mut VM) -> i32>(address(0));
    trampoline(code, r, &raw mut vm)
}
pub const EXIT_INTERPRET: i32 = 0;
pub const EXIT_ENTER: i32 = 1;
pub const EXIT_RETURNED: i32 = 2;
pub const EXIT_NATIVE: i32 = 3;

/// Returns false if executable memory is not available.
pub unsafe fn init() -> bool {
    let protection = libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC;
    let p = libc::mmap(null_mut(), CODE_SIZE, protection, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0);
    if p == libc::MAP_FAILED { return false; }
    let mut asm = Asm::new(std::slice::from_raw_parts_mut(p as *mut u8, CODE_SIZE));
    let a = &mut asm;

    // enter(code, frame, vm)
    a.bytes(&[0x53, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57]); // push rbx, rbp, r12 to r15
    a.ri(Q, group::SUB, RSP, 8);
    a.rr(Q, LOAD, R15, RDX);
    a.rr(Q, LOAD, RBX, RSI);
    a.rm(D, LOAD, R14, R15, vm_offset!(budget));
    a.store(RSP, R15, vm_offset!(sp));
    a.rr(D, BRANCH, 2, RDI);
    a.store(RAX, R15, vm_offset!(ret));
    a.store(RBX, R15, vm_offset!(r));
    a.mov_imm(RAX, EXIT_RETURNED as u64);
    let leave = a.pos;
    a.rm(D, STORE, R14, R15, vm_offset!(budget));
    a.ri(Q, group::ADD, RSP, 8);
    a.bytes(&[0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x5D, 0x5B]); // pop them back
    a.ret();
    // Drops all native frames and returns from `enter`.
    let leave_with = |a: &mut Asm, code: i32| {
        a.store(RBX, R15, vm_offset!(r));
        a.load(RSP, R15, vm_offset!(sp));
        a.mov_imm(RAX, code as u64);
        a.jmp_to(leave);
    };

    let exit = a.pos;
    a.store(RAX, R15, vm_offset!(pc));
    leave_with(a, EXIT_INTERPRET);

    jstub_enter = a.address(a.pos) as *mut u8;
    leave_with(a, EXIT_ENTER);

    jstub_native = a.address(a.pos) as *mut u8;
    a.rm(D, STORE, R14, R15, vm_offset!(budget));
    a.rr(Q, STORE, RBX, RDI);
    call_runtime(a, call_native as *const () as u64);
    let interrupted = a.jcc_short(cond::NE);
    a.load(RAX, R15, vm_offset!(ret));
    a.load(RBX, RBX, -8);
    a.ret();
    a.land_short(interrupted);
    a.load(RBX, RBX, -8);
    leave_with(a, EXIT_NATIVE);

    *JIT.get() = Some(Jit { asm, exit });
    true
}
