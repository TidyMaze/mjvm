//! Liveness and register allocation by graph coloring, shared by the native compilers.

use crate::ir::Ir;
use crate::op::Op;
use std::ops::Range;

/// Number of a machine register.
pub type Reg = u8;
/// Set of candidates: the most used virtual registers.
pub type Set = u128;
const MAX_CANDIDATES: usize = 128;
pub fn members(mut s: Set) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if s == 0 { return None; }
        let i = s.trailing_zeros() as usize;
        s &= s - 1;
        Some(i)
    })
}

/// Blocks and loops of a method.
pub struct Shape {
    /// Instructions, without their arguments.
    pub starts: Vec<usize>,
    /// Does something jump here? From below?
    pub leader: Vec<bool>,
    pub header: Vec<bool>,
    /// How many loops are around each instruction.
    depth: Vec<u8>,
}
impl Shape {
    pub unsafe fn of(ir: &Ir) -> Shape {
        let len = ir.ins.len();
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
        for h in handler_starts(ir) { leader[h] = true; }
        Shape { starts, leader, header, depth }
    }
}
unsafe fn handler_starts(ir: &Ir) -> impl Iterator<Item = usize> + '_ {
    let m = &*ir.bodies[0].method;
    (0..m.nex as usize).map(|h| ir.map[*m.ht.add(h) as usize])
}

/// Ways in from the interpreter, besides the start: loop headers, and after calls.
/// Pairs of an instruction of the method and the matching one in `ir`.
pub unsafe fn entry_points(ir: &Ir, shape: &Shape) -> Vec<(usize, usize)> {
    let method = &*ir.bodies[0].method;
    let mut seen = vec![false; method.nins as usize + 1];
    seen[0] = true;
    let mut found = vec![];
    let mut i = 0;
    while i < method.nins as usize {
        let x = &*method.ins.add(i);
        let op = crate::translate::op_of(x);
        let next = i + 1 + if op.has_args() { x.c as usize } else { 0 };
        let is_call = op.within(Op::INVS, Op::INVI).is_some();
        let is_header = shape.header[ir.map[i]] && ir.body[ir.map[i]] == 0;
        let at = if is_call { Some(next) } else { Some(i).filter(|_| is_header) };
        if let Some(at) = at.filter(|&at| !seen[at] && !ir.closed.get(ir.map[at]).is_some_and(|c| *c)) {
            seen[at] = true;
            found.push((at, ir.map[at]));
        }
        i = next;
    }
    found
}

/// What the frame already holds, along code without a way in: no need to write it again.
pub struct Saved {
    /// Registers whose home is up to date, now and before each instruction.
    pub clean: Set,
    pub before: Vec<Set>,
    /// Bodies whose frame has a header, and the call each of them says it is at.
    framed: Vec<bool>,
    calls: Vec<u64>,
}
impl Saved {
    pub fn new(ir: &Ir) -> Saved {
        Saved { clean: 0, before: vec![0; ir.ins.len() + 1], framed: vec![false; ir.bodies.len()], calls: vec![0; ir.bodies.len()] }
    }
    pub fn forget(&mut self) {
        self.clean = 0;
        self.framed.fill(false);
        self.calls.fill(0);
    }
    /// Is the header of this body still to be written? Notes it as done if `for_good`.
    pub fn needs_header(&mut self, body: usize, for_good: bool) -> bool { let needed = !self.framed[body]; self.framed[body] |= for_good; needed }
    /// Same for the place where a body is stopped. 0 says it is not known any more.
    pub fn needs_call(&mut self, body: usize, call: u64, for_good: bool) -> bool { let needed = self.calls[body] != call; if for_good { self.calls[body] = call; } needed }
    pub fn at_call(&mut self, body: usize, call: u64) { self.calls[body] = call; }
}

/// Where virtual registers live.
pub struct Registers {
    /// Virtual register -> candidate number, and back.
    pub candidate: Vec<Option<u8>>,
    pub vreg: Vec<usize>,
    /// Machine register of each candidate.
    pub color: Vec<Option<Reg>>,
    pub live_in: Vec<Set>,
    pub live_out: Vec<Set>,
    /// Candidates that are ever written: the others never need saving.
    pub written: Set,
}
impl Registers {
    pub fn bit(&self, v: usize) -> Set { self.candidate[v].map_or(0, |c| 1 << c) }
    pub fn loc(&self, v: usize) -> Option<Reg> { self.candidate[v].and_then(|c| self.color[c as usize]) }

    /// `general` and `floating` list the machine registers to use.
    pub unsafe fn allocate(ir: &Ir, shape: &Shape, general: &[Reg], floating: Range<Reg>) -> Registers {
        let len = ir.ins.len();
        let mut r = Registers { candidate: vec![None; ir.fp.len()], vreg: vec![], color: vec![], live_in: vec![0; len + 1], live_out: vec![0; len + 1], written: 0 };
        r.pick_candidates(ir, shape);
        r.compute_liveness(ir, shape);
        r.assign(ir, shape, general, floating);
        r
    }

    /// The most used virtual registers, counting eight times more per loop level.
    fn pick_candidates(&mut self, ir: &Ir, shape: &Shape) {
        let mut weight = vec![0u64; ir.fp.len()];
        for &i in &shape.starts {
            let w = 1 << (3 * shape.depth[i]);
            if let Some(d) = ir.def(i) { weight[d] += w; }
            ir.for_each_use(i, |v| weight[v] += w);
        }
        self.vreg = (0..weight.len()).filter(|&v| weight[v] != 0).collect();
        self.vreg.sort_by_key(|&v| std::cmp::Reverse(weight[v]));
        self.vreg.truncate(MAX_CANDIDATES);
        for (c, &v) in self.vreg.iter().enumerate() { self.candidate[v] = Some(c as u8); }
    }

    unsafe fn compute_liveness(&mut self, ir: &Ir, shape: &Shape) {
        // Per instruction (reads, writes) as sets, to iterate quickly.
        let effects: Vec<(Set, Set)> = shape.starts.iter().map(|&i| {
            let mut used = 0;
            ir.for_each_use(i, |v| used |= self.bit(v));
            for &v in ir.saved(i) { used |= self.bit(v); }
            (used, ir.def(i).map_or(0, |d| self.bit(d)))
        }).collect();
        self.written = effects.iter().fold(0, |s, e| s | e.1);
        let m = &*ir.bodies[0].method;
        if m.nex != 0 { self.written |= self.bit(m.excreg as usize); }
        loop {
            let mut changed = false;
            for (&i, &(used, defined)) in shape.starts.iter().zip(&effects).rev() {
                let mut s = if ir.op(i).falls_through() { self.live_in[ir.next(i)] } else { 0 };
                ir.for_each_target(i, |t| s |= self.live_in[t]);
                self.live_out[i] = s;
                s = s & !defined | used;
                if m.nex != 0 { s |= self.live_in_handlers(ir, i); }
                changed |= s != self.live_in[i];
                self.live_in[i] = s;
            }
            if !changed { break; }
        }
    }
    /// What exception handlers around an instruction need, in the frame.
    pub unsafe fn live_in_handlers(&self, ir: &Ir, i: usize) -> Set {
        let caught = self.bit((*ir.bodies[0].method).excreg as usize);
        ir.handlers_around(i).into_iter().fold(0, |s, h| s | self.live_in[h] & !caught)
    }

    unsafe fn assign(&mut self, ir: &Ir, shape: &Shape, general: &[Reg], floating: Range<Reg>) {
        // Interference: a register conflicts with those live when it is written, except the source of a move.
        let count = self.vreg.len();
        let mut conflicts = vec![0 as Set; count];
        let mut same_as = vec![None; count];
        for entry in std::iter::once(0).chain(handler_starts(ir)) {
            let s = self.live_in[entry];
            for c in members(s) { conflicts[c] |= s; }
        }
        for &i in &shape.starts {
            let Some(c) = ir.def(i).and_then(|d| self.candidate[d]) else { continue };
            let mut s = self.live_out[i];
            if ir.op(i) == Op::MOV {
                if let Some(source) = self.candidate[ir.ins[i].b as usize] {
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
            let fp = ir.fp[self.vreg[c]];
            let same_kind = |e: usize| ir.fp[self.vreg[e]] == fp;
            let taken = members(conflicts[c] & !(1 << c)).filter(|&e| same_kind(e)).filter_map(|e| self.color[e]).fold(0u32, |s, r| s | 1 << r);
            let free = |r: &Reg| taken >> r & 1 == 0;
            let hint = same_as[c].filter(|&e| same_kind(e)).and_then(|e| self.color[e]).filter(free);
            self.color[c] = hint.or_else(|| if fp { floating.clone().find(free) } else { general.iter().copied().find(free) });
        }
    }

    /// Among registers live after a call, those that nothing reads before the next call: they can stay in the frame.
    pub fn idle_after(&self, ir: &Ir, shape: &Shape, call: usize) -> Set {
        let mut used = 0;
        let mut i = ir.next(call);
        while i < ir.ins.len() && !shape.leader[i] {
            let op = ir.op(i);
            ir.for_each_use(i, |v| used |= self.bit(v));
            if op.within(Op::INVS, Op::INVI).is_some() { return !used; }
            if op.is_jump() || op.is_switch() || !op.falls_through() || matches!(op, Op::GUARD | Op::GUARDV) { return 0; }
            i = ir.next(i);
        }
        0
    }

    /// Writes nothing but a register that is not read afterwards.
    pub fn is_dead(&self, ir: &Ir, i: usize) -> bool {
        let (op, a) = (ir.op(i), ir.ins[i].a as usize);
        let pure = matches!(op, Op::MOV | Op::LDC | Op::I2L) || op.within(Op::IADDI, Op::ISUBI).is_some();
        pure && self.candidate[a].is_some() && self.live_out[i] & self.bit(a) == 0
    }
}
