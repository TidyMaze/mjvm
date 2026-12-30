//! Turns stack bytecode into register code.
//!
//! The operand stack is simulated: most loads, stores, dups and swaps disappear, because an entry
//! just remembers which register or constant holds its value. Entries are only forced into their
//! canonical register at the end of a basic block, where control flow may merge.

use crate::class::{findm, intern, load_class, newstr, symbol};
use crate::op::Op;
use crate::cores::{hold, publish};
use crate::vm::*;
use std::ffi::c_char;
use std::ptr::null_mut;

pub const NOREG: u16 = 0xFFFF;

pub fn is_fp(t: u8) -> bool { matches!(t, b'F' | b'D') }
pub fn is_wide(t: u8) -> bool { matches!(t, b'J' | b'D') }
/// Verification type of a descriptor letter: sub-int types are ints.
pub fn stack_type(t: u8) -> u8 { if matches!(t, b'J' | b'F' | b'D' | b'A' | b'V') { t } else { b'I' } }

/// Parameter types (as descriptor letters) and return type of a method descriptor.
pub fn signature(desc: &[u8]) -> (Vec<u8>, u8) {
    let mut params = vec![];
    let mut d = &desc[1..];
    while d[0] != b')' {
        let (t, rest) = desc_type(d);
        params.push(t);
        d = rest;
    }
    (params, desc_type(&d[1..]).0)
}

/// Read access to a class's constant pool.
#[derive(Clone, Copy)]
pub struct Pool(pub *mut Cp);
impl Pool {
    pub unsafe fn at(&self, i: usize) -> &'static Cp { &*self.0.add(i) }
    pub unsafe fn text(&self, i: usize) -> *const c_char { self.at(i).v.s }
    /// Name and descriptor of a NameAndType entry.
    pub unsafe fn name_type(&self, i: usize) -> (*const c_char, *const c_char) { (self.text(self.at(i).x as usize), self.text(self.at(i).y as usize)) }
    /// Name and descriptor of a field, method or invokedynamic entry.
    pub unsafe fn member(&self, i: usize) -> (*const c_char, *const c_char) { self.name_type(self.at(i).y as usize) }
}
unsafe fn be16(p: *const u8) -> usize { (*p as usize) << 8 | *p.add(1) as usize }

/// A row of the BootstrapMethods attribute.
pub struct Bootstrap(*const u8);
impl Bootstrap {
    pub unsafe fn get(k: *mut Class, index: usize) -> Bootstrap {
        let mut p = (*k).bsm;
        for _ in 0..index { p = p.add(4 + 2 * be16(p.add(2))); }
        Bootstrap(p)
    }
    pub unsafe fn method(&self) -> usize { be16(self.0) }
    pub unsafe fn count(&self) -> usize { be16(self.0.add(2)) }
    pub unsafe fn arg(&self, i: usize) -> usize { be16(self.0.add(4 + 2 * i)) }
}

/// Register code under construction, with the bytecode offset each instruction comes from.
#[derive(Default)]
pub struct Code {
    pub ins: Vec<Ins>,
    pub bpc: Vec<u16>,
    pub pc: usize,
}
impl Code {
    pub fn emit(&mut self, op: Op, a: u16, b: u16, c: u16, payload: u64) -> usize {
        self.ins.push(Ins { op: op as u16, a, b, c, u: payload });
        self.bpc.push(self.pc as u16);
        self.ins.len() - 1
    }
    /// Emits an instruction followed by its list of argument registers.
    pub fn emit_args(&mut self, op: Op, a: u16, regs: &[u16], payload: u64) -> usize {
        let i = self.emit(op, a, regs.len() as u16, regs.len().div_ceil(8) as u16, payload);
        for chunk in regs.chunks(8) {
            let mut r = [0u16; 8];
            r[..chunk.len()].copy_from_slice(chunk);
            // SAFETY: both are 16 plain bytes.
            self.ins.push(unsafe { std::mem::transmute::<[u16; 8], Ins>(r) });
            self.bpc.push(self.pc as u16);
        }
        i
    }
}

/// Jump table: `[low, count, default, targets...]` for a tableswitch,
/// `[0, count, default, key, target, ...]` for a lookupswitch.
fn leak_switch(low: i32, count: usize, default: i32, body: Vec<i32>) -> u64 {
    let mut v = vec![low, count as i32, default];
    v.extend(body);
    Box::leak(v.into_boxed_slice()).as_ptr() as u64
}

#[derive(Clone, Copy, PartialEq)]
enum Loc { Reg(u16), Const(u64) }
/// Operand stack entry. Long and double count as one.
#[derive(Clone, Copy)]
struct Entry { t: u8, loc: Loc }

/// Registers of a local variable slot. Slots reused for both kinds of values get a second register,
/// so that every register is either general purpose or floating point.
#[derive(Clone, Copy, Default)]
struct Local { gpr: u16, fp: u16 }

struct Translator {
    m: *mut Method,
    pool: Pool,
    code: Code,
    stack: Vec<Entry>,
    locals: Vec<Local>,
    /// Temporaries: `depth + 2` registers from each base.
    gpr_temps: u16,
    fp_temps: u16,
    depth: usize,
    /// Last instruction that defined a temporary, whose target may still be changed.
    last_def: Option<usize>,
    /// Stack types at each jump target, once known.
    at: Vec<Option<Vec<u8>>>,
}

impl Translator {
    fn is_used(&self, r: u16, except: Option<usize>) -> bool {
        self.stack.iter().enumerate().any(|(i, e)| Some(i) != except && e.loc == Loc::Reg(r))
    }
    fn temps(&self, t: u8) -> u16 { if is_fp(t) { self.fp_temps } else { self.gpr_temps } }
    /// A temporary no other entry refers to, the canonical one for `index` if possible.
    fn temp(&self, index: usize, t: u8, except: Option<usize>) -> u16 {
        let base = self.temps(t);
        let free = |i: &usize| !self.is_used(base + *i as u16, except);
        let i = Some(index).filter(|i| *i < self.depth + 2).filter(free).or_else(|| (0..self.depth + 2).rev().find(free));
        base + i.expect("one temporary more than stack entries") as u16
    }
    /// Copies `r` elsewhere if the stack still needs its value.
    fn evacuate(&mut self, r: u16, t: u8) {
        if !self.is_used(r, None) { return; }
        let q = self.temp(self.depth + 1, t, None);
        self.code.emit(Op::MOV, q, r, t as u16, 0);
        for e in &mut self.stack { if e.loc == Loc::Reg(r) { e.loc = Loc::Reg(q); } }
    }
    fn assign(&mut self, r: u16, e: Entry) {
        match e.loc {
            Loc::Const(c) => { self.code.emit(Op::LDC, r, 0, e.t as u16, c); }
            Loc::Reg(s) if s != r => { self.code.emit(Op::MOV, r, s, e.t as u16, 0); }
            _ => {}
        }
    }
    /// Makes sure entry `i` is in a register, and returns it.
    fn reg(&mut self, i: usize) -> u16 {
        match self.stack[i].loc {
            Loc::Reg(r) => r,
            Loc::Const(_) => {
                let r = self.temp(i, self.stack[i].t, Some(i));
                self.assign(r, self.stack[i]);
                self.stack[i].loc = Loc::Reg(r);
                r
            }
        }
    }
    /// Pops the top entry into a register.
    fn pop(&mut self) -> u16 {
        let r = self.reg(self.stack.len() - 1);
        self.stack.pop();
        r
    }
    /// Pops the two top entries: (below, top).
    fn pop2(&mut self) -> (u16, u16) {
        let n = self.stack.len();
        let (c, b) = (self.reg(n - 1), self.reg(n - 2));
        self.stack.truncate(n - 2);
        (b, c)
    }
    /// Puts the first `n` entries in their canonical registers.
    fn flush(&mut self, n: usize) {
        for i in 0..n {
            let r = self.temps(self.stack[i].t) + i as u16;
            if self.stack[i].loc == Loc::Reg(r) { continue; }
            self.evacuate(r, self.stack[i].t);
            self.assign(r, self.stack[i]);
            self.stack[i].loc = Loc::Reg(r);
        }
    }
    fn push(&mut self, t: u8, r: u16) { self.stack.push(Entry { t, loc: Loc::Reg(r) }); }
    fn push_const(&mut self, t: u8, c: u64) { self.stack.push(Entry { t, loc: Loc::Const(c) }); }
    fn push_int(&mut self, i: i32) { self.push_const(b'I', i as u32 as u64); }

    /// Emits an instruction whose result goes to a new stack entry.
    fn def(&mut self, op: Op, t: u8, b: u16, c: u16, payload: u64) -> usize {
        let r = self.temp(self.stack.len(), t, None);
        let i = self.code.emit(op, r, b, c, payload);
        self.last_def = Some(i);
        self.push(t, r);
        i
    }
    fn unary(&mut self, op: Op, t: u8, payload: u64) {
        let b = self.pop();
        self.def(op, t, b, 0, payload);
    }
    fn binary(&mut self, op: Op, t: u8) {
        let (b, c) = self.pop2();
        self.def(op, t, b, c, 0);
    }
    /// Integer arithmetic; `imm` is the variant with a constant right operand.
    fn arith(&mut self, op: Op, t: u8, imm: Op, commutative: bool) {
        let n = self.stack.len();
        if commutative && matches!(self.stack[n - 2].loc, Loc::Const(_)) && matches!(self.stack[n - 1].loc, Loc::Reg(_)) { self.stack.swap(n - 1, n - 2); }
        if let Loc::Const(c) = self.stack[n - 1].loc {
            let c = if self.stack[n - 1].t == b'J' { c as i64 } else { c as i32 as i64 };
            let division = matches!(op, Op::IDIV | Op::IREM | Op::LDIV | Op::LREM);
            if c == c as i32 as i64 && !(division && c == 0) {
                self.stack.pop();
                let b = self.pop();
                self.def(imm, t, b, 0, c as u32 as u64);
                return;
            }
        }
        self.binary(op, t);
    }

    fn local(&self, l: usize, t: u8) -> u16 { if is_fp(t) { self.locals[l].fp } else { self.locals[l].gpr } }
    fn store(&mut self, l: usize, t: u8) {
        let r = self.local(l, t);
        let last = self.stack.len() - 1;
        if self.is_used(r, Some(last)) {
            self.evacuate(r, t);
        } else if let (Loc::Reg(s), Some(d)) = (self.stack[last].loc, self.last_def) {
            // The value was just computed into a temporary nobody else reads: compute it into the local instead.
            let ins = self.code.ins[d];
            let end = d + 1 + if op_of(&ins).has_args() { ins.c as usize } else { 0 };
            if end == self.code.ins.len() && ins.a == s && s >= self.temps(t) && !self.is_used(s, Some(last)) {
                self.code.ins[d].a = r;
                self.last_def = None;
                self.stack.pop();
                return;
            }
        }
        if let Some(e) = self.stack.pop() { self.assign(r, e); }
        self.last_def = None;
    }

    /// Records the stack shape expected at a jump target.
    fn target(&mut self, pc: usize) {
        if self.at[pc].is_none() { self.at[pc] = Some(self.stack.iter().map(|e| e.t).collect()); }
    }
    /// Conditional or unconditional jump on the `pops` top entries. The target is a bytecode offset for now.
    fn branch(&mut self, op: Op, pops: usize, imm: bool, to: usize) {
        let n = self.stack.len();
        let kept = n - pops;
        let mut constant = 0;
        if imm {
            if let Loc::Const(c) = self.stack[n - 1].loc { constant = c as u32; }
            self.reg(n - 2);
        } else {
            for i in (kept..n).rev() { self.reg(i); }
        }
        self.flush(kept);
        // Read registers after the flush, which may have moved them.
        let get = |e: Entry| match e.loc { Loc::Reg(r) => r, Loc::Const(_) => 0 };
        let a = if pops > 0 { get(self.stack[kept]) } else { 0 };
        let b = if pops > 1 && !imm { get(self.stack[n - 1]) } else { 0 };
        self.stack.truncate(kept);
        self.code.emit(op, a, b, 0, constant as u64 | (to as u64) << 32);
        self.target(to);
    }

    /// Pops `count` entries as arguments, and pushes the result unless `ret` is void.
    fn invoke(&mut self, op: Op, count: usize, ret: u8, payload: u64) {
        let first = self.stack.len() - count;
        let mut regs = vec![];
        for i in first..self.stack.len() { self.reg(i); }
        for i in first..self.stack.len() {
            let r = self.reg(i);
            regs.push(r);
            if is_wide(self.stack[i].t) { regs.push(r); }
        }
        self.stack.truncate(first);
        let i = self.code.emit_args(op, NOREG, &regs, payload);
        self.last_def = None;
        if ret != b'V' {
            let r = self.temp(first, ret, None);
            self.code.ins[i].a = r;
            self.last_def = Some(i);
            self.push(ret, r);
        }
    }

    unsafe fn invokedynamic(&mut self, index: usize) {
        let k = (*self.m).cls;
        let pool = self.pool;
        let (name, desc) = pool.member(index);
        let boot = Bootstrap::get(k, pool.at(index).x as usize);
        let factory = pool.at(pool.at(boot.method()).y as usize);
        let factory_class = bytes(pool.text(pool.at(factory.x as usize).x as usize));
        let factory_name = bytes(pool.name_type(factory.y as usize).0);
        let (params, ret) = signature(bytes(desc));
        let ret = stack_type(ret);
        match factory_class {
            b"java/lang/invoke/StringConcatFactory" => {
                self.stringify_arguments(bytes(desc), params.len());
                let (recipe, consts) = if factory_name == b"makeConcat" {
                    (symbol(&vec![1u8; params.len()]), vec![])
                } else {
                    let consts = (1..boot.count()).map(|i| {
                        let c = pool.at(boot.arg(i));
                        intern(newstr(if c.tag == 8 { pool.text(c.x as usize) } else { symbol(b"?") }))
                    });
                    (pool.text(pool.at(boot.arg(0)).x as usize), consts.collect())
                };
                let c = Box::leak(Box::new(crate::native::Concat { recipe, desc, consts: Vec::leak(consts).as_mut_ptr() }));
                self.invoke(Op::CONCAT, params.len(), b'A', c as *mut _ as u64);
            }
            // Record methods are written in Java, in java.lang.Record.
            b"java/lang/runtime/ObjectMethods" => {
                let r = load_class(b"java/lang/Record");
                let end = bytes(desc).iter().position(|&c| c == b')').unwrap_or(0);
                let own: &[u8] = if params.len() == 2 { b"(Ljava/lang/Object;" } else { b"(" };
                let target = findm(r, name, symbol(&[own, &bytes(desc)[end..]].concat()));
                self.invoke(Op::INVSP, params.len(), ret, target as u64);
            }
            b"java/lang/runtime/SwitchBootstraps" => {
                // [count, (kind, value)...] where kind is the constant pool tag of the label.
                let mut labels = vec![Val::int(boot.count() as i32)];
                for i in 0..boot.count() {
                    let c = pool.at(boot.arg(i));
                    let (kind, v) = match c.tag {
                        7 | 107 => (7, Val { p: crate::class::cpclass(k, boot.arg(i) as i32).cast() }),
                        3 => (3, Val::int(c.v.i)),
                        8 => (8, Val::obj(intern(newstr(pool.text(c.x as usize))))),
                        t => (t as i32, Val::ZERO),
                    };
                    labels.extend([Val::int(kind), v]);
                }
                let (b, c) = self.pop2();
                self.def(Op::TYPESW, b'I', b, c, Vec::leak(labels).as_ptr() as u64);
            }
            _ => self.invoke(Op::RINDY, params.len(), ret, index as u64),
        }
    }
    /// Replaces object arguments of a concatenation by their String.valueOf.
    unsafe fn stringify_arguments(&mut self, desc: &[u8], count: usize) {
        let value_of = findm(vm.string, symbol(b"valueOf"), symbol(b"(Ljava/lang/Object;)Ljava/lang/String;"));
        let mut d = &desc[1..];
        for i in self.stack.len() - count..self.stack.len() {
            let (t, rest) = desc_type(d);
            let is_string = d.starts_with(b"Ljava/lang/String;");
            d = rest;
            let arg = self.reg(i);
            if t != b'A' || is_string { continue; }
            let r = self.temp(self.depth + 1, b'A', Some(i));
            self.code.emit_args(Op::INVS, r, &[arg], value_of as u64);
            self.stack[i].loc = Loc::Reg(r);
        }
    }
}

/// Opcode of a well-formed instruction (not an argument list).
pub fn op_of(i: &Ins) -> Op {
    debug_assert!(i.op <= Op::RCLS as u16);
    let op = unsafe { (&raw const i.op).read_volatile() };
    // Another thread may just have resolved the instruction: the operands must be read after the opcode.
    #[cfg(target_arch = "aarch64")]
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    // SAFETY: every instruction is emitted from an `Op`.
    unsafe { std::mem::transmute(op) }
}

// ---- Bytecode

struct Bytecode<'a>(&'a [u8]);
impl Bytecode<'_> {
    fn u8(&self, p: usize) -> usize { self.0[p] as usize }
    fn u16(&self, p: usize) -> usize { (self.u8(p)) << 8 | self.u8(p + 1) }
    fn i16(&self, p: usize) -> isize { self.u16(p) as i16 as isize }
    fn i32(&self, p: usize) -> i32 { (self.u16(p) << 16 | self.u16(p + 2)) as i32 }
    /// Target of a jump whose 16-bit displacement is at `p + 1`.
    fn jump(&self, p: usize) -> usize { p.wrapping_add_signed(self.i16(p + 1)) }
    fn far(&self, base: usize, p: usize) -> usize { base.wrapping_add_signed(self.i32(p) as isize) }

    fn len(&self, p: usize) -> usize {
        let table = (p + 4) & !3;
        match self.u8(p) {
            16 | 18 | 21..=25 | 54..=58 | 188 | 169 => 2,
            17 | 19 | 20 | 132 | 153..=168 | 178..=184 | 187 | 189 | 192 | 193 | 198 | 199 => 3,
            185 | 186 | 200 => 5,
            197 => 4,
            196 => if self.u8(p + 1) == 132 { 6 } else { 4 },
            170 => table + 12 + 4 * (self.i32(table + 8) - self.i32(table + 4) + 1) as usize - p,
            171 => table + 8 + 8 * self.i32(table + 4) as usize - p,
            _ => 1,
        }
    }
    /// Default target and (key, target) pairs of a switch.
    fn switch(&self, p: usize) -> (usize, Vec<(i32, usize)>) {
        let t = (p + 4) & !3;
        let default = self.far(p, t);
        let cases = if self.u8(p) == 170 {
            let (low, high) = (self.i32(t + 4), self.i32(t + 8));
            (low..=high).enumerate().map(|(i, k)| (k, self.far(p, t + 12 + 4 * i))).collect()
        } else {
            (0..self.i32(t + 4) as usize).map(|i| (self.i32(t + 8 + 8 * i), self.far(p, t + 12 + 8 * i))).collect()
        };
        (default, cases)
    }
    /// Local variable accessed at `p`, and whether it holds a floating point value.
    fn local_access(&self, p: usize) -> Option<(usize, bool)> {
        let wide = self.u8(p) == 196;
        let op = if wide { self.u8(p + 1) } else { self.u8(p) };
        let index = || if wide { self.u16(p + 2) } else { self.u8(p + 1) };
        let short = |first: usize| ((op - first) & 3, matches!((op - first) / 4, 2 | 3));
        match op {
            21..=25 => Some((index(), matches!(op, 23 | 24))),
            26..=45 => Some(short(26)),
            54..=58 => Some((index(), matches!(op, 56 | 57))),
            59..=78 => Some(short(59)),
            132 => Some((index(), false)),
            _ => None,
        }
    }
}

/// Fused comparison and jump: `op` is lcmp..dcmpg, `cond` the following ifxx (0 = eq .. 5 = le).
/// Returns the op, and whether operands must be swapped. NaN makes every plain comparison false,
/// so negated forms exist: "not less than" is not "greater or equal".
fn fuse_fp(op: usize, cond: usize) -> (Op, bool) {
    let base = if op >= 151 { Op::DJLT } else { Op::FJLT };
    let greater = matches!(op, 150 | 152); // the variant where NaN compares greater
    let (form, swap) = match (cond, greater) {
        (0, _) => (4, false),
        (1, _) => (5, false),
        (2, true) => (0, false),
        (3, true) => (1, false),
        (5, true) => (2, false),
        (_, true) => (3, false),
        (4, false) => (0, true),
        (5, false) => (1, true),
        (3, false) => (2, true),
        (_, false) => (3, true),
    };
    (base.plus(form), swap)
}

const LOAD_TYPES: &[u8] = b"IJFDA";
/// Suffix index (see `type_index`) of the array access opcodes, in bytecode order.
const ARRAY_KIND: [usize; 8] = [3, 4, 5, 6, 7, 0, 1, 2];

/// Fills in the register code of a method.
pub unsafe fn translate(m: *mut Method) {
    let _held = hold();
    if !(*m).ins.is_null() { return; } // another thread was faster
    let method = &mut *m;
    let code = Bytecode(std::slice::from_raw_parts(method.code, method.clen as usize));
    let len = code.0.len();
    let depth = method.ms as usize;
    let exceptions = slice(method.ex, method.nex);
    let synchronized = method.flags & ACC_SYNC != 0;

    // Jump targets, and which kinds of values each local variable slot holds.
    let mut leader = vec![false; len + 1];
    let (mut used_gpr, mut used_fp) = (vec![false; method.ml as usize], vec![false; method.ml as usize]);
    let mut fp_param = used_fp.clone();
    let mut l = 0;
    if method.flags & ACC_STATIC == 0 { used_gpr[0] = true; l = 1; }
    for t in signature(bytes(method.desc)).0 {
        if is_fp(t) { used_fp[l] = true; fp_param[l] = true; } else { used_gpr[l] = true; }
        l += 1 + is_wide(t) as usize;
    }
    let mut p = 0;
    while p < len {
        match code.u8(p) {
            153..=168 | 198 | 199 => leader[code.jump(p)] = true,
            200 => leader[code.far(p, p + 1)] = true,
            170 | 171 => {
                let (default, cases) = code.switch(p);
                leader[default] = true;
                for (_, t) in cases { leader[t] = true; }
            }
            _ => if let Some((l, fp)) = code.local_access(p) { if fp { used_fp[l] = true; } else { used_gpr[l] = true; } }
        }
        p += code.len(p);
    }

    // Registers: locals, second registers of mixed slots, then temporaries of each kind.
    let mut next = method.ml;
    let locals: Vec<Local> = (0..method.ml).map(|l| {
        let i = l as usize;
        if !(used_gpr[i] && used_fp[i]) { return Local { gpr: l, fp: l }; }
        next += 1;
        if fp_param[i] { Local { gpr: next - 1, fp: l } } else { Local { gpr: l, fp: next - 1 } }
    }).collect();
    let gpr_temps = next;
    let fp_temps = gpr_temps + depth as u16 + 2;
    method.nregs = (fp_temps + depth as u16 + 2).max(method.nslots);
    method.excreg = gpr_temps;
    let mut fp_reg = vec![0u8; method.nregs as usize];
    for (i, l) in locals.iter().enumerate() { if used_fp[i] { fp_reg[l.fp as usize] = 1; } }
    fp_reg[fp_temps as usize..(fp_temps as usize + depth + 2)].fill(1);
    method.rfp = Vec::leak(fp_reg).as_mut_ptr();

    let mut t = Translator { m, pool: Pool((*method.cls).cp), code: Code::default(), stack: vec![], locals, gpr_temps, fp_temps, depth, last_def: None, at: vec![None; len + 1] };
    for e in exceptions.iter() {
        leader[e.handler as usize] = true;
        t.at[e.handler as usize].get_or_insert_with(|| vec![b'A']);
    }

    let mut index_of = vec![0i32; len + 1]; // bytecode offset -> instruction
    let mut live = true;
    if synchronized { t.code.emit(Op::SYNCIN, 0, 0, 0, 0); }
    let mut p = 0;
    while p < len {
        t.code.pc = p;
        if leader[p] {
            if live { t.flush(t.stack.len()); t.target(p); }
            t.stack.clear();
            for ty in t.at[p].clone().unwrap_or_default() {
                let r = t.temps(ty) + t.stack.len() as u16;
                t.push(ty, r);
            }
            live = true;
            t.last_def = None;
        }
        index_of[p] = t.code.ins.len() as i32;
        if live { live = t.instruction(&code, &mut p, &leader, &mut index_of); }
        p += code.len(p);
    }
    index_of[len] = t.code.ins.len() as i32;

    // Jump targets become displacements between instructions.
    let mut ins = t.code.ins;
    let mut i = 0;
    while i < ins.len() {
        let op = op_of(&ins[i]);
        let rel = |target: i32| index_of[target as usize] - i as i32;
        if op.is_jump() {
            let x = &mut ins[i];
            x.u = x.u & 0xFFFF_FFFF | (rel(x.target()) as u32 as u64) << 32;
        } else if op.is_switch() {
            for t in crate::ir::table_targets(&ins[i]) { *t = rel(*t); }
        }
        i += 1 + if op.has_args() { ins[i].c as usize } else { 0 };
    }
    method.ht = Vec::leak(exceptions.iter().map(|e| index_of[e.handler as usize]).collect::<Vec<_>>()).as_mut_ptr();
    method.nins = ins.len() as u32;
    method.bpc = Vec::leak(t.code.bpc).as_mut_ptr();
    publish();
    (&raw mut method.ins).write_volatile(Vec::leak(ins).as_mut_ptr());
}

impl Translator {
    /// Translates the instruction at `p`. Returns false if control does not reach the next one.
    /// A comparison fused with the jump after it moves `p` to that jump.
    unsafe fn instruction(&mut self, c: &Bytecode, p: &mut usize, leader: &[bool], index_of: &mut [i32]) -> bool {
        let at = *p;
        let wide = c.u8(at) == 196;
        let o = if wide { c.u8(at + 1) } else { c.u8(at) };
        let byte = || if wide { c.u16(at + 2) } else { c.u8(at + 1) };
        let index = || c.u16(at + 1);
        let synchronized = (*self.m).flags & ACC_SYNC != 0;
        let n = self.stack.len();
        match o {
            0 => {}
            1 => self.push_const(b'A', 0),
            2..=8 => self.push_int(o as i32 - 3),
            9 | 10 => self.push_const(b'J', o as u64 - 9),
            11..=13 => self.push_const(b'F', ((o - 11) as f32).to_bits() as u64),
            14 | 15 => self.push_const(b'D', ((o - 14) as f64).to_bits()),
            16 => self.push_int(byte() as i8 as i32),
            17 => self.push_int(index() as i16 as i32),
            18..=20 => {
                let i = if o == 18 { byte() } else { index() };
                let k = self.pool.at(i);
                match k.tag {
                    3 => self.push_int(k.v.i),
                    4 => self.push_const(b'F', k.v.i as u32 as u64),
                    5 => self.push_const(b'J', k.v.j as u64),
                    6 => self.push_const(b'D', k.v.j as u64),
                    8 => self.push_const(b'A', intern(newstr(self.pool.text(k.x as usize))) as u64),
                    _ => { self.def(Op::RCLS, b'A', 0, b'A' as u16, i as u64); }
                }
            }
            21..=45 => {
                let (t, l) = if o < 26 { (LOAD_TYPES[o - 21], byte()) } else { (LOAD_TYPES[(o - 26) / 4], (o - 26) & 3) };
                self.push(t, self.local(l, t));
            }
            46..=53 => self.binary(Op::ALD_B.plus(ARRAY_KIND[o - 46]), b"IJFDAIII"[o - 46]),
            54..=58 => self.store(byte(), LOAD_TYPES[o - 54]),
            59..=78 => self.store((o - 59) & 3, LOAD_TYPES[(o - 59) / 4]),
            79..=86 => {
                let (v, i, a) = (self.reg(n - 1), self.reg(n - 2), self.reg(n - 3));
                self.stack.truncate(n - 3);
                self.code.emit(Op::AST_B.plus(ARRAY_KIND[o - 79]), v, a, i, 0);
            }
            87 => { self.stack.pop(); }
            88 => self.stack.truncate(n - if is_wide(self.stack[n - 1].t) { 1 } else { 2 }),
            89 => self.stack.push(self.stack[n - 1]),
            // dup_x1, dup_x2, dup2, dup2_x1, dup2_x2: copy a group of entries below another one
            90..=94 => {
                let group = if o >= 92 && !is_wide(self.stack[n - 1].t) { 2 } else { 1 };
                let skipped = match o { 92 => 0, 90 | 93 => 1, _ => if is_wide(self.stack[n - group - 1].t) { 1 } else { 2 } };
                let copy = self.stack[n - group..].to_vec();
                let to = n - group - skipped;
                self.stack.splice(to..to, copy);
            }
            95 => self.stack.swap(n - 1, n - 2),
            96..=115 => {
                let t = b"IJFD"[(o - 96) % 4];
                let family = (o - 96) / 4; // add, sub, mul, div, rem
                match t {
                    b'I' => self.arith(Op::IADD.plus(family), t, Op::IADDI.plus(family), matches!(family, 0 | 2)),
                    b'J' => self.arith(Op::LADD.plus(family), t, Op::LADDI.plus(family), matches!(family, 0 | 2)),
                    b'F' => self.binary(Op::FADD.plus(family), t),
                    _ => self.binary(Op::DADD.plus(family), t),
                }
            }
            116..=119 => self.unary(Op::INEG.plus(o - 116), b"IJFD"[o - 116], 0),
            120..=131 => {
                let family = (o - 120) / 2; // shl, shr, ushr, and, or, xor
                let (op, imm, t) = if o % 2 == 0 { (Op::ISHL, Op::ISHLI, b'I') } else { (Op::LSHL, Op::LSHLI, b'J') };
                self.arith(op.plus(family), t, imm.plus(family), family > 2);
            }
            132 => {
                let (l, d) = if wide { (c.u16(at + 2), c.i16(at + 4) as i32) } else { (c.u8(at + 1), c.u8(at + 2) as i8 as i32) };
                let r = self.local(l, b'I');
                self.evacuate(r, b'I');
                self.code.emit(Op::IADDI, r, r, 0, d as u32 as u64);
                self.last_def = None;
            }
            133..=147 => self.unary(Op::I2L.plus(o - 133), b"JFDIFDIJDIJFIII"[o - 133], 0),
            148..=152 => {
                let q = at + 1;
                let next = c.u8(q);
                if !(153..=158).contains(&next) || leader[q] {
                    self.binary(Op::LCMP.plus(o - 148), b'I');
                    return true;
                }
                let (cond, to) = (next - 153, c.jump(q));
                index_of[q] = self.code.ins.len() as i32;
                self.code.pc = q;
                *p = q;
                if o == 148 {
                    let small = matches!(self.stack[n - 1].loc, Loc::Const(c) if c as i64 == c as i32 as i64);
                    self.branch(if small { Op::LJEQI } else { Op::LJEQ }.plus(cond), 2, small, to);
                } else {
                    let (op, swap) = fuse_fp(o, cond);
                    if swap { self.stack.swap(n - 1, n - 2); }
                    self.branch(op, 2, false, to);
                }
            }
            153..=158 => { self.push_int(0); self.branch(Op::IJEQI.plus(o - 153), 2, true, c.jump(at)); }
            159..=164 => {
                let imm = matches!(self.stack[n - 1].loc, Loc::Const(_));
                self.branch(if imm { Op::IJEQI } else { Op::IJEQ }.plus(o - 159), 2, imm, c.jump(at));
            }
            165 | 166 => self.branch(Op::AJEQ.plus(o - 165), 2, false, c.jump(at)),
            198 | 199 => self.branch(Op::AJNULL.plus(o - 198), 1, false, c.jump(at)),
            167 => { self.branch(Op::JMP, 0, false, c.jump(at)); return false; }
            200 => { self.branch(Op::JMP, 0, false, c.far(at, at + 1)); return false; }
            170 | 171 => {
                let (default, cases) = c.switch(at);
                self.reg(n - 1);
                self.flush(n - 1);
                let r = self.pop();
                self.target(default);
                for &(_, t) in &cases { self.target(t); }
                let (op, low, body) = if o == 170 {
                    (Op::TSWITCH, cases.first().map_or(0, |c| c.0), cases.iter().map(|&(_, t)| t as i32).collect())
                } else {
                    (Op::LSWITCH, 0, cases.iter().flat_map(|&(k, t)| [k, t as i32]).collect())
                };
                self.code.emit(op, r, 0, 0, leak_switch(low, cases.len(), default as i32, body));
                return false;
            }
            172..=176 => {
                let r = self.pop();
                if synchronized { self.code.emit(Op::SYNCOUT, 0, 0, 0, 0); }
                self.code.emit(Op::RETV, r, 0, 0, 0);
                return false;
            }
            177 => {
                if synchronized { self.code.emit(Op::SYNCOUT, 0, 0, 0, 0); }
                self.code.emit(if (*self.m).isclinit != 0 { Op::CLDONE } else { Op::RET }, 0, 0, 0, 0);
                return false;
            }
            178..=181 => {
                let i = index();
                let t = stack_type(desc_type(bytes(self.pool.member(i).1)).0);
                match o {
                    178 => { self.def(Op::RGETS, t, 0, t as u16, i as u64); }
                    179 => { let v = self.pop(); self.code.emit(Op::RPUTS, v, 0, t as u16, i as u64); }
                    180 => self.unary(Op::RGETF, t, i as u64),
                    _ => { let (b, v) = self.pop2(); self.code.emit(Op::RPUTF, v, b, 0, i as u64); }
                }
            }
            182..=185 => {
                let i = index();
                let (name, desc) = self.pool.member(i);
                let class = self.pool.text(self.pool.at(self.pool.at(i).x as usize).x as usize);
                if o == 184 && bytes(name) == b"sqrt" && bytes(class) == b"java/lang/Math" {
                    self.unary(Op::DSQRT, b'D', 0);
                    return true;
                }
                let (params, ret) = signature(bytes(desc));
                if o == 182 && crate::bridge::is_polymorphic(bytes(class), bytes(name)) {
                    let target = crate::bridge::method(name, desc);
                    if target.is_null() { crate::fatal("cannot generate a method handle call"); }
                    self.invoke(Op::INVSC, params.len() + 1, stack_type(ret), target as u64);
                    return true;
                }
                // The opcode goes along: it tells static, special and virtual calls apart.
                self.invoke(Op::RINV, params.len() + (o != 184) as usize, stack_type(ret), i as u64 | (o as u64) << 32);
            }
            186 => self.invokedynamic(index()),
            187 => { self.def(Op::RNEW, b'A', 0, 0, index() as u64); }
            188 => {
                let k = load_class(&[b'[', b"ZCFDBSIJ"[byte() - 4]]);
                self.unary(Op::NEWARR, b'A', k as u64);
            }
            189 => self.unary(Op::RNEWARR, b'A', index() as u64),
            190 => self.unary(Op::ARRLEN, b'I', 0),
            191 => { let r = self.pop(); self.code.emit(Op::THROW, r, 0, 0, 0); return false; }
            192 => { let r = self.reg(n - 1); self.code.emit(Op::RCAST, r, 0, 0, index() as u64); }
            193 => self.unary(Op::RINST, b'I', index() as u64),
            194 | 195 => { let r = self.pop(); self.code.emit(if o == 194 { Op::MONIN } else { Op::MONOUT }, r, 0, 0, 0); }
            197 => self.invoke(Op::RMULTI, c.u8(at + 3), b'A', index() as u64),
            _ => crate::fatal(&format!("unsupported opcode {o} in {}.{}", text((*(*self.m).cls).name), text((*self.m).name))),
        }
        true
    }
}

// ---- Lambdas: a synthetic class whose only method is written directly in register code

const PRIMITIVES: [(u8, &str, &str); 8] = [
    (b'Z', "java/lang/Boolean", "boolean"), (b'B', "java/lang/Byte", "byte"), (b'C', "java/lang/Character", "char"), (b'S', "java/lang/Short", "short"),
    (b'I', "java/lang/Integer", "int"), (b'J', "java/lang/Long", "long"), (b'F', "java/lang/Float", "float"), (b'D', "java/lang/Double", "double"),
];
fn primitive(t: u8) -> (u8, &'static str, &'static str) { *PRIMITIVES.iter().find(|p| p.0 == t).unwrap_or(&PRIMITIVES[7]) }
/// Primitive a wrapper class descriptor stands for.
fn unboxed(desc: &[u8]) -> Option<u8> { PRIMITIVES.iter().find(|p| desc.strip_prefix(b"L").and_then(|d| d.strip_suffix(b";")) == Some(p.1.as_bytes())).map(|p| p.0) }

struct LambdaBuilder { code: Code, fp: Vec<u8> }
impl LambdaBuilder {
    fn reg(&mut self, t: u8) -> u16 { self.fp.push(is_fp(t) as u8); self.fp.len() as u16 - 1 }
    unsafe fn call(&mut self, op: Op, class: &str, name: &str, desc: &str, arg: u16, ret: u8) -> u16 {
        let m = findm(load_class(class.as_bytes()), symbol(name.as_bytes()), symbol(desc.as_bytes()));
        let r = self.reg(ret);
        self.code.emit_args(op, r, &vec![arg; (*m).nslots as usize], m as u64);
        r
    }
    fn widen(&mut self, r: u16, from: u8, to: u8) -> u16 {
        let op = match (stack_type(from), stack_type(to)) {
            (f, t) if f == t => return r,
            (b'I', b'J') => Op::I2L, (b'I', b'F') => Op::I2F, (b'I', _) => Op::I2D,
            (b'J', b'F') => Op::L2F, (b'J', _) => Op::L2D,
            _ => Op::F2D,
        };
        let q = self.reg(to);
        self.code.emit(op, q, r, 0, 0);
        q
    }
    /// Converts a value of type `from` (more precisely `actual`, a descriptor) to type `to`.
    unsafe fn adapt(&mut self, r: u16, from: u8, actual: &[u8], to: u8) -> u16 {
        if from == b'A' && to != b'A' {
            let (t, class, name) = primitive(unboxed(actual).unwrap_or(to));
            let v = self.call(Op::INVSP, class, &format!("{name}Value"), &format!("(){}", t as char), r, stack_type(t));
            return self.widen(v, t, to);
        }
        if from != b'A' && to == b'A' {
            let (t, class, _) = primitive(from);
            return self.call(Op::INVSC, class, "valueOf", &format!("({})L{class};", t as char), r, b'A');
        }
        if from == to { r } else { self.widen(r, from, to) }
    }
}
/// Splits a descriptor into one descriptor per parameter, plus the return type.
pub fn split_desc(desc: &[u8]) -> (Vec<&[u8]>, &[u8]) {
    let mut params = vec![];
    let mut d = &desc[1..];
    while d[0] != b')' {
        let rest = desc_type(d).1;
        params.push(&d[..d.len() - rest.len()]);
        d = rest;
    }
    (params, &d[1..])
}
fn kind(d: &[u8]) -> u8 { desc_type(d).0 }

/// Class of the lambda created by an invokedynamic of `host`. Captured values become its fields.
/// Returns null with a pending exception on failure.
pub unsafe fn lambda_class(host: *mut Class, name: *const c_char, desc: *const c_char, boot: Bootstrap) -> *mut Class {
    let pool = Pool((*host).cp);
    let method_type = |i: usize| pool.text(pool.at(boot.arg(i)).x as usize);
    let (erased, actual) = (method_type(0), bytes(method_type(2)));
    let handle = pool.at(boot.arg(1));
    let target = pool.at(handle.y as usize);
    let (captured, iface) = split_desc(bytes(desc));
    let iface = load_class(&iface[1..iface.len() - 1]);
    let owner = crate::class::cpclass(host, target.x as i32);
    if iface.is_null() || owner.is_null() { return null_mut(); }
    let (target_name, target_desc) = pool.name_type(target.y as usize);
    let callee = findm(owner, target_name, target_desc);
    if callee.is_null() {
        crate::class::throw("java/lang/NoSuchMethodError", Some(&text(target_name)));
        return null_mut();
    }

    static SERIAL: Global<u32> = Global::new(0);
    *SERIAL.get() += 1;
    let full_name = format!("{}$$Lambda/{}", text((*host).name), SERIAL.get());
    let zero: Class = std::mem::zeroed();
    let k: *mut Class = Box::leak(Box::new(Class { name: symbol(full_name.as_bytes()), sup: vm.object, flags: ACC_FINAL, state: C_DONE, depth: 1, src: (*host).src, supers: (*vm.object).supers, ..zero }));
    (*k).supers[1] = k;
    (*k).ifs = Vec::leak(vec![iface]).as_mut_ptr();
    (*k).nifs = 1;
    let fields: Vec<Field> = captured.iter().map(|d| Field { name: symbol(b"c"), desc: symbol(d), flags: 0, off: 0, cls: k, sv: Val::ZERO }).collect();
    (*k).nf = fields.len() as i32;
    (*k).fields = Vec::leak(fields).as_mut_ptr();
    let zero: Method = std::mem::zeroed();
    let m = Box::leak(Box::new(Method { cls: k, name, desc: erased, flags: 1, ..zero }));
    crate::class::method_init(m);
    (*k).methods = m;
    (*k).nm = 1;
    crate::class::link_class(k);

    // Handle kinds: 6 = static, 7 = special, 8 = constructor.
    let constructor = handle.x == 8;
    let has_receiver = !matches!(handle.x, 6 | 8);
    let (callee_params, callee_ret) = split_desc(bytes((*callee).desc));
    let mut wanted: Vec<u8> = if has_receiver { vec![b'A'] } else { vec![] };
    wanted.extend(callee_params.iter().map(|d| kind(d)));

    let mut b = LambdaBuilder { code: Code::default(), fp: vec![0; m.nslots as usize] };
    b.code.emit(Op::NOP, 0, 0, 0, 0);
    let mut args = vec![];
    let instance = if constructor {
        let r = b.reg(b'A');
        b.code.emit(Op::RNEW, r, 1, 0, owner as u64); // b = 1: the payload is the class itself
        args.push(r);
        r
    } else { NOREG };
    let mut push = |r: u16, t: u8| { args.push(r); if is_wide(t) { args.push(r); } };
    let mut wanted = wanted.into_iter();
    for f in Class::fields(k).iter() {
        let t = kind(bytes(f.desc));
        let r = b.reg(t);
        b.code.emit(Op::GETF_B.plus(type_index(t)), r, 0, 0, f.off as u64);
        if let Some(to) = wanted.next() { push(b.adapt(r, t, bytes(f.desc), to), to); }
    }
    let (erased_params, erased_ret) = split_desc(bytes(erased));
    let (actual_params, actual_ret) = split_desc(actual);
    let mut slot = 1;
    for (e, a) in erased_params.iter().zip(&actual_params) {
        let t = kind(e);
        b.fp[slot as usize] = is_fp(t) as u8;
        if let Some(to) = wanted.next() { push(b.adapt(slot, t, a, to), to); }
        slot += 1 + is_wide(t) as u16;
    }

    let (from, to) = (if constructor { b'V' } else { kind(callee_ret) }, kind(erased_ret));
    let result = if from == b'V' { NOREG } else { b.reg(from) };
    let fixed = (*callee).flags & (ACC_PRIVATE | ACC_FINAL) != 0 || (*(*callee).cls).flags & ACC_FINAL != 0;
    let (op, payload) = if (*callee).flags & ACC_STATIC != 0 { (Op::INVSC, callee as u64) }
        else if constructor || handle.x == 7 || fixed { (Op::INVSP, callee as u64) }
        else if (*(*callee).cls).flags & ACC_INTERFACE != 0 { (Op::INVI, new_call_site(callee) as u64) }
        else { (Op::INVV, callee as u64) };
    b.code.emit_args(op, result, &args, payload);
    if to == b'V' {
        b.code.emit(Op::RET, 0, 0, 0, 0);
    } else if constructor {
        b.code.emit(Op::RETV, instance, 0, 0, 0);
    } else {
        let precise = if from == b'A' && (to == b'A' || unboxed(callee_ret).is_some()) { callee_ret } else { actual_ret };
        let r = b.adapt(result, from, precise, to);
        b.code.emit(Op::RETV, r, 0, 0, 0);
    }
    m.nregs = b.fp.len() as u16;
    m.rfp = Vec::leak(b.fp).as_mut_ptr();
    m.nins = b.code.ins.len() as u32;
    m.bpc = Vec::leak(b.code.bpc).as_mut_ptr();
    m.ins = Vec::leak(b.code.ins).as_mut_ptr();
    m.ht = Vec::leak(vec![0]).as_mut_ptr();
    k
}

/// Empty inline cache for an interface call site.
pub fn new_call_site(im: *mut Method) -> *mut ICall {
    Box::leak(Box::new(ICall { im, n: 0, e: [ICallEntry { k: null_mut(), m: null_mut() }; 4] }))
}
