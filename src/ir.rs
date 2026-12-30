//! What the JIT compiles: a copy of a method's register code where small callees are expanded in place.
//!
//! Each inlined body gets fresh virtual registers, and remembers where its frame would have been.
//! That slot is the home of each register in memory, so compiled code can stop at any instruction
//! and leave exactly the frames the interpreter expects.

use crate::op::Op;
use crate::translate::{is_wide, op_of, signature, stack_type, NOREG};
use crate::vm::*;
use std::ptr::null_mut;

const MAX_DEPTH: usize = 7;
const MAX_BODIES: usize = 250;
const MAX_REGS: usize = 4000;
/// Slots of all frames together: must fit in the headroom above a thread's stack limit.
pub const MAX_FRAME: usize = 900;
/// Instructions inlining may add.
const BUDGET: usize = 700;
/// Calls before a method is worth inlining.
const WARM: u32 = 30;

pub struct Body {
    pub method: *mut Method,
    /// First slot of its frame, relative to the outermost one.
    pub base: usize,
    /// First virtual register.
    regs: usize,
    /// Calling body, and the call. The outermost body is its own caller.
    pub caller: usize,
    pub call: *mut Ins,
}

pub struct Ir {
    pub ins: Vec<Ins>,
    /// Interpreter instruction each one comes from, and the body it belongs to.
    pub origin: Vec<*mut Ins>,
    pub body: Vec<u8>,
    pub bodies: Vec<Body>,
    /// Per virtual register: is it floating point, and its slot in memory.
    pub fp: Vec<bool>,
    pub home: Vec<u16>,
    /// Position of each instruction of the outermost method.
    pub map: Vec<usize>,
    /// Calls of `Integer.valueOf` and the like, expanded.
    #[cfg(not(target_family = "wasm"))]
    pub boxes: Vec<crate::scalar::Boxing>,
    /// What exits must build, by instruction. See `scalar`.
    #[cfg(not(target_family = "wasm"))]
    pub plans: crate::scalar::Plans,
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    /// Instructions where the interpreter cannot come back: it has real objects where the code has none.
    pub closed: Vec<bool>,
    budget: usize,
    /// Private copies of jump tables, which `ins` points to.
    tables: Vec<Box<[i32]>>,
}

/// Argument registers following an instruction.
unsafe fn args_after<'a>(i: *const Ins) -> &'a [u16] { std::slice::from_raw_parts(i.add(1) as *const u16, (*i).b as usize) }

/// Default target and other targets of a jump table, as displacements.
pub unsafe fn table_targets<'a>(i: &Ins) -> impl Iterator<Item = &'a mut i32> {
    let table = std::slice::from_raw_parts_mut(i.ptr::<i32>(), table_len(i));
    let step = if op_of(i) == Op::TSWITCH { 1 } else { 2 };
    let (head, cases) = table.split_at_mut(3);
    head[2..].iter_mut().chain(cases.iter_mut().skip(step - 1).step_by(step))
}
unsafe fn table_len(i: &Ins) -> usize { 3 + *i.ptr::<i32>().add(1) as usize * if op_of(i) == Op::TSWITCH { 1 } else { 2 } }

impl Ir {
    pub unsafe fn build(m: *mut Method) -> Ir {
        let mut ir = Ir { ins: vec![], origin: vec![], body: vec![], bodies: vec![], fp: vec![], home: vec![], map: vec![], #[cfg(not(target_family = "wasm"))] boxes: vec![], #[cfg(not(target_family = "wasm"))] plans: Default::default(), closed: vec![], budget: BUDGET, tables: vec![] };
        ir.add_body(m, 0, 0, null_mut());
        ir.map = ir.expand(0, NOREG);
        #[cfg(not(target_family = "wasm"))]
        crate::scalar::run(&mut ir);
        ir
    }

    // ---- Queries
    pub fn op(&self, i: usize) -> Op { op_of(&self.ins[i]) }
    pub fn next(&self, i: usize) -> usize { i + 1 + if self.op(i).has_args() { self.ins[i].c as usize } else { 0 } }
    pub fn args(&self, i: usize) -> &[u16] {
        // SAFETY: argument lists are copied along with their instruction.
        unsafe { args_after(&self.ins[i]) }
    }
    /// Captured values of a new lambda: virtual register, offset and type index of the field.
    #[cfg(not(target_family = "wasm"))]
    pub unsafe fn captures(&self, i: usize) -> Vec<(usize, i32, usize)> {
        let mut regs = self.args(i).iter();
        Class::fields(self.ins[i].ptr()).iter().filter_map(|f| {
            let t = bytes(f.desc)[0];
            let v = *regs.next()? as usize;
            if matches!(t, b'J' | b'D') { regs.next(); }
            Some((v, f.off as i32, type_index(t)))
        }).collect()
    }
    #[cfg(not(target_family = "wasm"))]
    pub fn def(&self, i: usize) -> Option<usize> {
        let x = &self.ins[i];
        (self.op(i).format()[0] == b'd' && x.a != NOREG).then_some(x.a as usize)
    }
    #[cfg(not(target_family = "wasm"))]
    pub fn for_each_use(&self, i: usize, mut f: impl FnMut(usize)) {
        let x = &self.ins[i];
        let op = self.op(i);
        for (kind, r) in op.format().iter().zip([x.a, x.b, x.c]) { if *kind == b'u' { f(r as usize); } }
        if op.has_args() { for &r in self.args(i) { f(r as usize); } }
        // They lock `this`, or the class. Only the outermost method can be synchronized.
        if matches!(op, Op::SYNCIN | Op::SYNCOUT) && unsafe { (*self.bodies[0].method).flags } & ACC_STATIC == 0 { f(0); }
    }
    /// Registers that an exit at this instruction needs, besides those the instruction uses.
    #[cfg(not(target_family = "wasm"))]
    pub fn saved(&self, i: usize) -> &[usize] { self.plans.get(&i).map_or(&[], |p| &p.1) }
    /// Starts of the exception handlers around an instruction.
    #[cfg(not(target_family = "wasm"))]
    pub unsafe fn handlers_around(&self, i: usize) -> Vec<usize> {
        let m = &*self.bodies[0].method;
        if m.nex == 0 { return vec![]; }
        let (mut origin, mut body) = (self.origin[i], self.body[i] as usize);
        while body != 0 { (origin, body) = (self.bodies[body].call, self.bodies[body].caller); }
        let pc = *m.bpc.add(origin.offset_from(m.ins) as usize);
        let around = slice(m.ex, m.nex).iter().enumerate().filter(|(_, e)| pc >= e.start && pc < e.end);
        around.map(|(h, _)| self.map[*m.ht.add(h) as usize]).collect()
    }
    pub fn for_each_target(&self, i: usize, mut f: impl FnMut(usize)) {
        let x = &self.ins[i];
        let op = self.op(i);
        if op.is_jump() { f(i.wrapping_add_signed(x.target() as isize)); }
        else if matches!(op, Op::GUARD | Op::GUARDV) { f(i + x.b as usize); }
        else if op.is_switch() { unsafe { for t in table_targets(x) { f(i.wrapping_add_signed(*t as isize)); } } }
    }

    /// Object that a MONIN, MONOUT, SYNCIN or SYNCOUT is about: a register, or else a class.
    #[cfg(not(target_family = "wasm"))]
    pub unsafe fn monitor(&self, i: usize) -> Result<usize, *mut Obj> {
        let m = &*self.bodies[0].method;
        if matches!(self.op(i), Op::MONIN | Op::MONOUT) { Ok(self.ins[i].a as usize) }
        else if m.flags & ACC_STATIC == 0 { Ok(0) }
        else { Err(crate::class::mirror(m.cls)) }
    }

    // ---- Construction
    unsafe fn add_body(&mut self, m: *mut Method, base: usize, caller: usize, call: *mut Ins) -> usize {
        let regs = self.fp.len();
        for (r, fp) in std::slice::from_raw_parts((*m).rfp, (*m).nregs as usize).iter().enumerate() {
            self.fp.push(*fp != 0);
            self.home.push((base + r) as u16);
        }
        self.bodies.push(Body { method: m, base, regs, caller, call });
        self.bodies.len() - 1
    }
    fn push(&mut self, x: Ins, origin: *mut Ins, body: usize) -> usize {
        self.ins.push(x);
        self.origin.push(origin);
        self.body.push(body as u8);
        self.ins.len() - 1
    }
    /// Copies an instruction already renamed, and its arguments.
    unsafe fn push_with_args(&mut self, x: Ins, origin: *mut Ins, body: usize) {
        self.push(x, origin, body);
        let base = self.bodies[body].regs as u16;
        for (n, chunk) in args_after(origin).chunks(8).enumerate() {
            let mut regs = [0u16; 8];
            for (r, a) in regs.iter_mut().zip(chunk) { *r = a + base; }
            self.push(std::mem::transmute::<[u16; 8], Ins>(regs), origin.add(n + 1), body);
        }
    }

    /// Method to inline at a call: the only possible target, or number `n` of those seen so far.
    unsafe fn candidate(&mut self, x: &Ins, caller: usize, n: usize) -> Option<*mut Method> {
        let t = match op_of(x) {
            Op::INVS | Op::INVSP => x.ptr(),
            Op::INVI => { let site: *mut ICall = x.ptr(); if (*site).n > 3 { return None; } (*site).e[n].m }
            Op::INVV => { let t: *mut Method = x.ptr(); if (*t).over != 0 || (*t).flags & ACC_ABSTRACT != 0 { return None; } t }
            _ => return None,
        };
        let m = t.as_ref()?;
        if m.ins.is_null() || m.nex != 0 || m.hot < WARM || m.isclinit != 0 || m.flags & ACC_SYNC != 0 { return None; }
        let (mut depth, mut recursion, mut k) = (0, 0, caller);
        loop {
            recursion += (self.bodies[k].method == t) as usize;
            if k == 0 { break; }
            depth += 1;
            k = self.bodies[k].caller;
        }
        let size = m.nins as usize;
        let max_size = if recursion > 0 { 24 } else if depth == 0 { 60 } else { 36 };
        if size > max_size || depth > MAX_DEPTH || recursion > 2 || size > self.budget || self.bodies.len() > MAX_BODIES { return None; }
        if self.frame_after(caller) + m.nregs as usize > MAX_FRAME || self.fp.len() + m.nregs as usize > MAX_REGS { return None; }
        self.budget -= size;
        Some(t)
    }
    /// Where the frame of a method called from this body goes.
    pub fn frame_after(&self, body: usize) -> usize { unsafe { self.bodies[body].base + (*self.bodies[body].method).nregs as usize + FRAME_HEADER } }

    /// Expands a call, if worthwhile. Interface calls get up to three bodies, each behind a check of the class.
    unsafe fn inline(&mut self, x: &Ins, origin: *mut Ins, caller: usize) -> bool {
        let op = op_of(x);
        #[cfg(not(target_family = "wasm"))]
        if matches!(op, Op::INVV | Op::INVSP) && (*x.ptr::<Method>()).cls == vm.object && bytes((*x.ptr::<Method>()).name) == b"getClass" {
            let base = self.bodies[caller].regs as u16;
            let op = if x.a == NOREG { Op::GCHK } else { Op::GETCLS };
            let object = args_after(origin)[0] + base;
            self.push(if x.a == NOREG { Ins { op: op as u16, a: object, b: 0, c: 0, u: 0 } } else { Ins { op: op as u16, a: x.a, b: object, c: 0, u: 0 } }, origin, caller);
            return true;
        }
        let Some(first) = self.candidate(x, caller, 0) else { return false };
        let base = self.bodies[caller].regs as u16;
        let args = args_after(origin);
        let mut target = Some(first);
        #[cfg(not(target_family = "wasm"))]
        let start = self.ins.len();
        let mut guard: Option<usize> = None;
        let mut ends = vec![];
        let mut n = 0;
        while let Some(t) = target {
            if let Some(g) = guard.take() { self.ins[g].b = (self.ins.len() - g) as u16; }
            let check = |op: Op, payload: u64| Ins { op: op as u16, a: args[0] + base, b: 0, c: 0, u: payload };
            match op {
                Op::INVSP => { self.push(check(Op::GCHK, 0), origin, caller); }
                Op::INVI => guard = Some(self.push(check(Op::GUARD, (*x.ptr::<ICall>()).e[n].k as u64), origin, caller)),
                Op::INVV => guard = Some(self.push(check(Op::GUARDV, x.u), origin, caller)),
                _ => {}
            }
            let body = self.add_body(t, self.frame_after(caller), caller, origin);
            let first_reg = self.bodies[body].regs as u16;
            let mut types = if (*t).flags & ACC_STATIC == 0 { vec![b'A'] } else { vec![] };
            types.extend(signature(bytes((*t).desc)).0);
            let mut slot = 0;
            for ty in types {
                let mov = Ins { op: Op::MOV as u16, a: first_reg + slot, b: args[slot as usize] + base, c: stack_type(ty) as u16, u: 0 };
                self.push(mov, origin, caller);
                slot += 1 + is_wide(ty) as u16;
            }
            self.expand(body, x.a);
            if guard.is_some() { ends.push(self.push(Ins { op: Op::JMP as u16, a: 0, b: 0, c: 0, u: 0 }, origin, caller)); }
            n += 1;
            target = if op == Op::INVI && n < 3 { self.candidate(x, caller, n) } else { None };
        }
        if let Some(g) = guard {
            // None of them: the call itself.
            self.ins[g].b = (self.ins.len() - g) as u16;
            self.push_with_args(*x, origin, caller);
            for j in ends { self.jump_to_end(j); }
        }
        #[cfg(not(target_family = "wasm"))]
        if op == Op::INVS && x.a != NOREG && bytes((*first).name) == b"valueOf" {
            let class = (*first).cls;
            let primitive = match bytes((*class).name) {
                b"java/lang/Integer" => b'I', b"java/lang/Long" => b'J', b"java/lang/Character" => b'C', b"java/lang/Short" => b'S', _ => 0,
            };
            if bytes((*first).desc)[1] == primitive && bytes((*first).desc)[2] == b')' {
                self.boxes.push(crate::scalar::Boxing { start, end: self.ins.len(), class, value: (args[0] + base) as usize, result: x.a as usize });
            }
        }
        true
    }
    /// Makes the JMP at `j` land after the last instruction so far.
    fn jump_to_end(&mut self, j: usize) { self.ins[j].u = ((self.ins.len() - j) as u64) << 32; }

    /// Appends the code of a body, its result going to `result`. Returns the position of each instruction.
    unsafe fn expand(&mut self, body: usize, result: u16) -> Vec<usize> {
        let m = &*self.bodies[body].method;
        let base = self.bodies[body].regs as u16;
        let count = m.nins as usize;
        let mut map = vec![0; count + 1];
        let mut returns = vec![];
        let mut jumps = vec![]; // (position, index in the method)
        let mut i = 0;
        while i < count {
            map[i] = self.ins.len();
            let origin = m.ins.add(i);
            let mut x = *origin;
            let op = op_of(&x);
            let format = op.format();
            if format[0] != b'-' && x.a != NOREG { x.a += base; }
            if format[1] != b'-' { x.b += base; }
            if format[2] != b'-' { x.c += base; }
            if op.has_args() {
                if !self.inline(&x, origin, body) { self.push_with_args(x, origin, body); }
                i += x.c as usize;
            } else if body != 0 && matches!(op, Op::RET | Op::RETV) {
                if op == Op::RETV && result != NOREG { self.push(Ins { op: Op::MOV as u16, a: result, b: x.a, c: m.ret as u16, u: 0 }, origin, body); }
                returns.push(self.push(Ins { op: Op::JMP as u16, a: 0, b: 0, c: 0, u: 0 }, origin, body));
            } else {
                if op.is_switch() {
                    let copy: Box<[i32]> = std::slice::from_raw_parts(x.ptr::<i32>(), table_len(&x)).into();
                    x.u = copy.as_ptr() as u64;
                    self.tables.push(copy);
                }
                if op.is_jump() || op.is_switch() { jumps.push((self.ins.len(), i)); }
                self.push(x, origin, body);
            }
            i += 1;
        }
        map[count] = self.ins.len();
        for j in returns { self.jump_to_end(j); }
        for (at, i) in jumps {
            let moved = |d: i32| map[i.wrapping_add_signed(d as isize)] as i32 - at as i32;
            let x = &mut self.ins[at];
            if op_of(x).is_jump() { x.u = x.u & 0xFFFF_FFFF | (moved(x.target()) as u32 as u64) << 32; }
            else { for t in table_targets(x) { *t = moved(*t); } }
        }
        map
    }
}
