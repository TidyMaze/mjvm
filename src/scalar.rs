//! Removes objects that never leave the compiled code: their fields become virtual registers.
//!
//! An object stays virtual if every use of it is understood here: fields and elements, checks of its class,
//! copies. It must not be stored elsewhere, nor passed to a real call, nor live across one. Compiled code can
//! still stop anywhere: the exit then builds the virtual objects the interpreter needs, from a `Plan`.

use crate::class::{find_field, is_a};
use crate::heap::{alloc, newarr, urgent};
use crate::ir::{table_targets, Ir};
use crate::op::Op;
use crate::regalloc::{entry_points, Shape};
use crate::vm::*;
use std::collections::BTreeMap;

const MAX_OBJECTS: usize = 60;
const MAX_FIELDS: usize = 16;
/// Virtual registers and fields followed.
const MAX_TRACKED: usize = 600;
const MAX_ROUNDS: usize = 12;

/// `Integer.valueOf(x)` expanded in place, and the same for other boxes.
pub struct Boxing { pub start: usize, pub end: usize, pub class: *mut Class, pub value: usize, pub result: usize }

/// Objects to build when compiled code stops, and the frame slots that point to them.
#[derive(Default)]
pub struct Plan { objects: Vec<Build>, slots: Vec<(u16, usize)> }
struct Build { class: *mut Class, len: i32, boxed: bool, fields: Vec<(u32, u8, Source)> }
enum Source { Slot(u16), Object(usize) }

/// Called by exits, on the outermost frame.
pub extern "C" fn build_objects(r: *mut Val, plan: *const Plan) -> i32 {
    unsafe {
        let plan = &*plan;
        let objects: Vec<*mut Obj> = plan.objects.iter().map(|b| {
            if b.boxed { if let Some(o) = cached_box(b, r) { return o; } }
            // The interpreter collects as soon as it can. Until then, there is a reserve.
            urgent(|| if (*b.class).elem.is_null() { alloc(b.class, (*b.class).isize) } else { newarr(b.class, b.len) })
        }).collect();
        for (b, &o) in plan.objects.iter().zip(&objects) {
            for (offset, t, source) in &b.fields {
                let to = Obj::field::<u8>(o, *offset);
                match source {
                    Source::Object(k) => *to.cast() = objects[*k],
                    // Little-endian: the low bytes of a slot are the value.
                    Source::Slot(s) => std::ptr::copy_nonoverlapping(r.add(*s as usize) as *const u8, to, type_size(*t) as usize),
                }
            }
        }
        for &(slot, k) in &plan.slots { *r.add(slot as usize) = Val::obj(objects[k]); }
        0
    }
}
/// Small boxes are shared. The library keeps them in `C`, by increasing value.
unsafe fn cached_box(b: &Build, r: *mut Val) -> Option<*mut Obj> {
    let (offset, t, Source::Slot(slot)) = &b.fields[0] else { return None };
    let v = *r.add(*slot as usize);
    let cache = Obj::slice::<*mut Obj>((*find_field(b.class, "C")).sv.a);
    let read = |p: *const u8| match t { b'J' => *p.cast::<i64>(), b'I' => *p.cast::<i32>() as i64, b'S' => *p.cast::<i16>() as i64, _ => *p.cast::<u16>() as i64 };
    let first = read(Obj::field::<u8>(cache[0], *offset));
    let o = *cache.get(read(&raw const v as *const u8).checked_sub(first)? as usize)?;
    Some(o)
}

/// What is known of a register at some point.
#[derive(Clone, Copy, PartialEq)]
enum Known { Nothing, Object(usize), Int(i32) }
use Known::*;
type State = Vec<Known>;

/// A place where an object is created.
struct Site {
    at: usize,
    class: *mut Class,
    /// Elements of an array.
    len: Option<i32>,
    /// Offset and type of each field, inherited ones included.
    fields: Vec<(u32, u8)>,
    /// Its first field, among tracked places.
    first: usize,
    boxing: Option<usize>,
    escapes: bool,
}

type Bits = Vec<u64>;
fn has(b: &Bits, n: usize) -> bool { b[n / 64] >> (n % 64) & 1 != 0 }
fn add(b: &mut Bits, n: usize) { b[n / 64] |= 1 << (n % 64); }
fn remove(b: &mut Bits, n: usize) { b[n / 64] &= !(1 << (n % 64)); }

struct Pass<'a> {
    ir: &'a mut Ir,
    starts: Vec<usize>,
    /// Virtual register -> tracked place, and back. Fields come after registers.
    place: Vec<Option<u16>>,
    vregs: Vec<usize>,
    places: usize,
    sites: Vec<Site>,
    site_at: BTreeMap<usize, usize>,
    leader: Vec<bool>,
    /// Loop headers of the outermost method: the interpreter enters there, with real objects.
    entered: Vec<bool>,
    live: Vec<Bits>,
    /// State before each block, once reached.
    states: BTreeMap<usize, State>,
}

/// Rewrites the code. Does nothing if no object can be removed.
pub unsafe fn run(ir: &mut Ir) {
    let len = ir.ins.len();
    let starts: Vec<usize> = std::iter::successors(Some(0), |&i| Some(ir.next(i)).filter(|&n| n < len)).collect();
    let Some(mut p) = Pass::new(ir, starts) else { return };
    p.compute_liveness();
    for _ in 0..MAX_ROUNDS {
        let before = p.remaining();
        if before == 0 { return; }
        p.follow_all();
        if p.remaining() == before { return p.rewrite(); }
    }
}

impl<'a> Pass<'a> {
    unsafe fn new(ir: &'a mut Ir, starts: Vec<usize>) -> Option<Pass<'a>> {
        let mut sites = vec![];
        for &i in &starts {
            let x = &ir.ins[i];
            match ir.op(i) {
                Op::NEW | Op::MKLAM => sites.push(Site { at: i, class: x.ptr(), len: None, fields: fields_of(x.ptr()), first: 0, boxing: None, escapes: false }),
                Op::NEWARR => sites.push(Site { at: i, class: x.ptr(), len: Some(0), fields: vec![], first: 0, boxing: None, escapes: false }),
                _ => {}
            }
        }
        for (n, b) in ir.boxes.iter().enumerate() {
            sites.retain(|s| s.at < b.start || s.at >= b.end);
            sites.push(Site { at: b.start, class: b.class, len: None, fields: fields_of(b.class), first: 0, boxing: Some(n), escapes: false });
        }
        // Lengths of arrays, for those that are constants close by: checked again later.
        for s in sites.iter_mut().filter(|s| s.len.is_some()) {
            let size = ir.ins[s.at].b as usize;
            let mut length = None;
            for &i in starts.iter().take_while(|&&i| i < s.at) { if ir.def(i) == Some(size) { length = (ir.op(i) == Op::LDC).then(|| ir.ins[i].u as i32); } }
            let n = length.filter(|n| (0..=MAX_FIELDS as i32).contains(n)).unwrap_or(-1);
            let t = match (*s.class).etype { 0 => b'A', t => t };
            s.len = Some(n);
            s.fields = (0..n.max(0)).map(|k| (DATA as u32 + ((k as u32) << (*s.class).eshift), t)).collect();
        }
        sites.retain(|s| s.len != Some(-1) && s.fields.len() <= MAX_FIELDS);
        if sites.is_empty() || sites.len() > MAX_OBJECTS { return None; }

        // Registers that may hold these objects, or that only instructions on them read: an index, a length, the
        // other side of a comparison. See `keep`.
        let mut tracked = vec![false; ir.fp.len()];
        for s in &sites { match s.boxing { Some(n) => { let b = &ir.boxes[n]; tracked[b.result] = true; tracked[b.value] = true; } None => tracked[ir.ins[s.at].a as usize] = true } }
        loop {
            let mut changed = false;
            for &i in &starts {
                let x = &ir.ins[i];
                let (known, op) = (|v: u16| tracked[v as usize], ir.op(i));
                let more: [Option<u16>; 2] = match op {
                    Op::MOV if ir.fp[x.a as usize] => [None; 2],
                    Op::MOV if known(x.a) || known(x.b) => [Some(x.a), Some(x.b)],
                    Op::GETF_A if known(x.b) => [Some(x.a), None],
                    Op::ALD_A if known(x.b) => [Some(x.a), Some(x.c)],
                    Op::NEWARR if known(x.a) => [Some(x.b), None],
                    Op::AJEQ | Op::AJNE if known(x.a) || known(x.b) => [Some(x.a), Some(x.b)],
                    _ if op.within(Op::ALD_B, Op::AST_A).is_some() && known(x.b) => [Some(x.c), None],
                    _ => [None; 2],
                };
                for v in more.into_iter().flatten() { changed |= !tracked[v as usize]; tracked[v as usize] = true; }
            }
            if !changed { break; }
        }
        let vregs: Vec<usize> = (0..tracked.len()).filter(|&v| tracked[v]).collect();
        let mut place = vec![None; tracked.len()];
        for (n, &v) in vregs.iter().enumerate() { place[v] = Some(n as u16); }
        let mut places = vregs.len();
        for s in &mut sites { s.first = places; places += s.fields.len(); }
        if places > MAX_TRACKED { return None; }

        let len = ir.ins.len();
        let (mut leader, mut header) = (vec![false; len + 1], vec![false; len + 1]);
        for &i in &starts { ir.for_each_target(i, |t| { leader[t] = true; header[t] |= t <= i; }); }
        let entered = (0..=len).map(|i| i < len && header[i] && ir.body[i] == 0).collect();
        // Boxes are followed from their start to their end.
        for b in &ir.boxes { leader[b.end] = true; }
        let site_at = sites.iter().enumerate().map(|(n, s)| (s.at, n)).collect();
        Some(Pass { ir, starts, place, vregs, places, sites, site_at, leader, entered, live: vec![], states: BTreeMap::new() })
    }
    fn remaining(&self) -> usize { self.sites.iter().filter(|s| !s.escapes).count() }

    /// Which tracked registers the interpreter would still read, before each instruction.
    unsafe fn compute_liveness(&mut self) {
        let (ir, words) = (&*self.ir, self.vregs.len().div_ceil(64));
        let mut live = vec![vec![0u64; words]; ir.ins.len() + 1];
        let m = &*ir.bodies[0].method;
        let handlers: Vec<Vec<usize>> = if m.nex == 0 { vec![] } else { self.starts.iter().map(|&i| ir.handlers_around(i)).collect() };
        loop {
            let mut changed = false;
            for (n, &i) in self.starts.iter().enumerate().rev() {
                let mut s = if ir.op(i).falls_through() { live[ir.next(i)].clone() } else { vec![0; words] };
                ir.for_each_target(i, |t| for (a, b) in s.iter_mut().zip(&live[t]) { *a |= b; });
                if let Some(p) = ir.def(i).and_then(|d| self.place[d]) { remove(&mut s, p as usize); }
                ir.for_each_use(i, |v| if let Some(p) = self.place[v] { add(&mut s, p as usize); });
                for h in handlers.get(n).into_iter().flatten() { for (a, b) in s.iter_mut().zip(&live[*h]) { *a |= b; } }
                if s != live[i] { live[i] = s; changed = true; }
            }
            if !changed { break; }
        }
        self.live = live;
    }

    fn known(&self, s: &State, v: u16) -> Known { self.place.get(v as usize).copied().flatten().map_or(Nothing, |p| s[p as usize]) }
    /// The object that a register holds, if it is virtual so far.
    fn object(&self, s: &State, v: u16) -> Option<usize> { match self.known(s, v) { Object(k) if !self.sites[k].escapes => Some(k), _ => None } }
    /// Every virtual object reachable from live registers.
    fn held(&self, s: &State, live: &Bits) -> Vec<usize> {
        let mut found = vec![];
        for (p, k) in s[..self.vregs.len()].iter().enumerate() {
            if let Object(k) = k { if has(live, p) && !found.contains(k) { found.push(*k); } }
        }
        let mut n = 0;
        while n < found.len() {
            for k in &s[self.fields(found[n])] { if let Object(k) = k { if !found.contains(k) { found.push(*k); } } }
            n += 1;
        }
        found
    }
    fn fields(&self, site: usize) -> std::ops::Range<usize> { let s = &self.sites[site]; s.first..s.first + s.fields.len() }
    /// The object, and all it points to, must be real.
    fn escape(&mut self, site: usize) { self.sites[site].escapes = true; }

    // ---- Following objects through the code
    unsafe fn follow_all(&mut self) {
        self.states.clear();
        let mut work = vec![];
        self.reach(0, &vec![Nothing; self.places], &mut work);
        let entries = entry_points(self.ir, &Shape::of(self.ir));
        loop {
            while let Some(i) = work.pop() { self.follow(i, &mut work); }
            // After a call that always leaves compiled code, the interpreter can come back.
            let visited = self.visited();
            let Some(&(_, at)) = entries.iter().find(|&&(_, at)| at < visited.len() && !visited[at]) else { break };
            self.leader[at] = true;
            self.reach(at, &vec![Nothing; self.places], &mut work);
        }
    }
    unsafe fn visited(&self) -> Vec<bool> {
        let mut seen = vec![false; self.ir.ins.len()];
        let mut state = None;
        for &i in &self.starts {
            if let Some(s) = self.states.get(&i) { state = Some(s.clone()); }
            seen[i] = state.is_some();
            state = state.and_then(|mut s| (self.step(i, &mut s).next == Some(self.ir.next(i))).then_some(s));
        }
        seen
    }
    unsafe fn follow(&mut self, start: usize, work: &mut Vec<usize>) {
        let mut s = self.states[&start].clone();
        let mut i = start;
        loop {
            let before = s.clone();
            let step = self.step(i, &mut s);
            for k in step.escaping { self.escape(k); }
            let op = self.ir.op(i);
            if op.within(Op::INVS, Op::INVI).is_some() {
                let mut live = self.live[self.ir.next(i)].clone();
                if let Some(p) = self.ir.def(i).and_then(|d| self.place[d]) { remove(&mut live, p as usize); }
                for h in self.ir.handlers_around(i) { for (a, b) in live.iter_mut().zip(&self.live[h]) { *a |= b; } }
                for k in self.held(&before, &live) { self.escape(k); }
            }
            for t in step.targets { self.reach(t, &s, work); }
            let Some(next) = step.next else { break };
            if next >= self.ir.ins.len() { break; }
            if self.leader[next] { self.reach(next, &s, work); break; }
            i = next;
        }
    }
    /// Merges a state into the one before a block.
    fn reach(&mut self, to: usize, s: &State, work: &mut Vec<usize>) {
        let mut incoming = s.clone();
        if self.entered[to] {
            // The interpreter may enter here, with real objects.
            for k in self.held(s, &self.live[to]) { self.escape(k); }
            incoming.fill(Nothing);
        }
        let Some(old) = self.states.get(&to) else {
            self.states.insert(to, incoming);
            work.push(to);
            return;
        };
        if *old == incoming { return; }
        let old = old.clone();
        let mut reachable = self.held(&incoming, &self.live[to]);
        reachable.extend(self.held(&old, &self.live[to]));
        let mut merged = old.clone();
        for p in 0..self.places {
            if old[p] == incoming[p] { continue; }
            merged[p] = Nothing;
            let matters = if p < self.vregs.len() { has(&self.live[to], p) } else { reachable.iter().any(|&k| self.fields(k).contains(&p)) };
            if matters { for k in [old[p], incoming[p]] { if let Object(k) = k { self.escape(k); } } }
        }
        if merged != old { self.states.insert(to, merged); work.push(to); }
    }

    /// Effect of an instruction. The code left for it is in `code`.
    unsafe fn step(&self, i: usize, s: &mut State) -> Step {
        let ir = &*self.ir;
        let (x, op) = (ir.ins[i], ir.op(i));
        let mut step = Step { next: op.falls_through().then(|| ir.next(i)), targets: vec![], escaping: vec![], code: Code::Same };

        if let Some(k) = self.site_at.get(&i).copied().filter(|&k| !self.sites[k].escapes) {
            let site = &self.sites[k];
            let (result, after) = match site.boxing { Some(n) => { let b = &ir.boxes[n]; (b.result, b.end) } None => (x.a as usize, ir.next(i)) };
            if site.len.is_some() && self.known(s, x.b) != site.len.map_or(Nothing, Int) { step.escaping.push(k); }
            // An older one is still in use: two objects cannot share registers.
            let mut live = self.live[after].clone();
            let Some(p) = self.place[result] else { unreachable!() };
            remove(&mut live, p as usize);
            if self.held(s, &live).contains(&k) { step.escaping.push(k); }
            let captured: Vec<Known> = match (op, site.boxing) {
                (_, Some(n)) => vec![self.known(s, ir.boxes[n].value as u16)],
                (Op::MKLAM, _) => ir.captures(i).iter().map(|&(v, _, _)| self.known(s, v as u16)).collect(),
                _ => vec![Nothing; site.fields.len()],
            };
            for v in s.iter_mut() { if *v == Object(k) { *v = Nothing; } }
            for (p, v) in self.fields(k).zip(captured) { s[p] = if v == Object(k) { Nothing } else { v }; }
            s[p as usize] = Object(k);
            step.next = Some(after);
            step.code = Code::Create(k);
            return step;
        }

        let decide = |step: &mut Step, taken: bool, target: usize| {
            if taken { step.next = None; step.targets.push(target); step.code = Code::Jump(target); } else { step.code = Code::Nothing; }
        };
        let to = i.wrapping_add_signed(x.target() as isize);
        let class = |k: usize| self.sites[k].class;
        let mut result = Nothing;
        let (a, b) = (self.object(s, x.a), self.object(s, x.b));
        match op {
            Op::MOV => {
                result = self.known(s, x.b);
                if b.is_some() { step.code = Code::Nothing; } else if matches!(result, Object(_)) { result = Nothing; }
            }
            Op::LDC => if !ir.fp[x.a as usize] { result = Int(x.u as i32); },
            Op::GCHK if a.is_some() => step.code = Code::Nothing,
            Op::GUARD | Op::GUARDV => match a {
                Some(k) if !(*class(k)).elem.is_null() => { step.escaping.push(k); step.targets.push(i + x.b as usize); }
                Some(k) => {
                    let same = if op == Op::GUARD { class(k) as u64 == x.u } else { let m: *mut Method = x.ptr(); *(*class(k)).vt.add((*m).vidx as usize) == m };
                    decide(&mut step, !same, i + x.b as usize);
                }
                None => step.targets.push(i + x.b as usize),
            },
            Op::AJNULL | Op::AJNNULL if a.is_some() => decide(&mut step, op == Op::AJNNULL, to),
            Op::AJEQ | Op::AJNE if a.is_some() || b.is_some() => {
                // An object that never left is no other object. But boxes can be shared.
                if [a, b].into_iter().flatten().any(|k| self.sites[k].boxing.is_some()) {
                    step.escaping.extend([a, b].into_iter().flatten());
                    step.targets.push(to);
                } else { decide(&mut step, (a == b) == (op == Op::AJEQ), to); }
            }
            Op::INST if b.is_some() => { let Some(k) = b else { unreachable!() }; let yes = is_a(class(k), x.ptr()); result = Int(yes as i32); step.code = Code::Constant(x.a, yes as i32); }
            Op::CAST if a.is_some_and(|k| is_a(class(k), x.ptr())) => step.code = Code::Nothing,
            Op::ARRLEN if b.is_some() => { let n = b.and_then(|k| self.sites[k].len).unwrap_or(0); result = Int(n); step.code = Code::Constant(x.a, n); }
            // Always an exit, except for RCAST, which lets null pass.
            _ if op >= Op::RGETF => {
                if op == Op::RCAST { if a.is_none() { return step; } step.code = Code::Exit; }
                step.next = None;
            }
            _ if op.within(Op::GETF_B, Op::PUTF_A).is_some() || op.within(Op::ALD_B, Op::AST_A).is_some() => {
                let read = op.within(Op::GETF_B, Op::GETF_A).or(op.within(Op::ALD_B, Op::ALD_A));
                let is_array = op.within(Op::ALD_B, Op::AST_A).is_some();
                let value = if read.is_none() { a } else { None };
                let field = b.and_then(|k| {
                    let site = &self.sites[k];
                    if !is_array { return site.fields.iter().position(|f| f.0 == x.imm() as u32); }
                    match self.known(s, x.c) { Int(n) if n >= 0 && (n as usize) < site.fields.len() => Some(n as usize), _ => None }
                });
                // Storing in an array checks the class.
                let allowed = op != Op::AST_A || b.is_some_and(|k| { let e = (*class(k)).elem; e == vm.object || value.is_some_and(|v| is_a(class(v), e)) });
                match (b, field) {
                    (Some(k), Some(f)) if allowed => {
                        let p = self.sites[k].first + f;
                        if read.is_some() {
                            result = s[p];
                            step.code = if matches!(result, Object(_)) { Code::Nothing } else { Code::Read(x.a, p) };
                        } else if value == Some(k) {
                            step.escaping.push(k); // points to itself
                        } else {
                            s[p] = match self.known(s, x.a) { Object(_) if value.is_none() => Nothing, v => v };
                            step.code = if value.is_some() { Code::Nothing } else { Code::Write(p, x.a, self.sites[k].fields[f].1) };
                        }
                    }
                    _ => { step.escaping.extend(b); step.escaping.extend(value); }
                }
            }
            _ => {
                ir.for_each_use(i, |v| step.escaping.extend(self.object(s, v as u16)));
                ir.for_each_target(i, |t| step.targets.push(t));
            }
        }
        if let Some(p) = ir.def(i).and_then(|d| self.place[d]) { s[p as usize] = result; }
        step
    }

    // ---- Rewriting
    unsafe fn rewrite(self) {
        // Registers and frame slots for the fields, above everything else.
        let top = (0..self.ir.bodies.len()).map(|b| self.ir.frame_after(b)).max().unwrap_or(0);
        let mut slots = 0;
        let mut register = vec![0u16; self.places];
        for k in 0..self.sites.len() {
            if self.sites[k].escapes { continue; }
            for p in self.fields(k) {
                register[p] = (self.ir.fp.len() + slots) as u16;
                slots += 1;
            }
        }
        if top + slots > crate::ir::MAX_FRAME { return; }
        let first = self.ir.fp.len();
        for site in self.sites.iter().filter(|s| !s.escapes) {
            for &(_, t) in &site.fields {
                let n = self.ir.home.len();
                self.ir.home.push((top + n - first) as u16);
                self.ir.fp.push(matches!(t, b'F' | b'D'));
            }
        }
        let len = self.ir.ins.len();
        let mut current: Option<State> = None;
        let mut out = Rewritten { moved: vec![0; len + 1], ..Default::default() };
        // Jumps to update: position, old position of the target.
        let mut jumps: Vec<(usize, usize)> = vec![];
        let mut switches: Vec<(usize, usize)> = vec![];
        let mut skip = 0;
        let mut wanted = false; // an exit may be asked for here
        for n in 0..self.starts.len() {
            let i = self.starts[n];
            let next = self.ir.next(i);
            out.moved[i..next].fill(out.ins.len());
            if i < skip { continue; }
            if let Some(s) = self.states.get(&i) { current = Some(s.clone()); }
            wanted |= self.leader[i];
            let at = out.ins.len();
            let (origin, body) = (self.ir.origin[i], self.ir.body[i]);
            let emit = |out: &mut Rewritten, op: Op, a: u16, b: u16, c: u16, u: u64| { out.ins.push(Ins { op: op as u16, a, b, c, u }); out.origin.push(origin); out.body.push(body); };
            let Some(state) = current.take() else { self.copy(i, &mut out, &mut jumps, &mut switches); continue };
            let mut s = state.clone();
            let step = self.step(i, &mut s);
            if step.next == Some(next) { current = Some(s); }
            let can_stop = match step.code { Code::Same => may_exit(self.ir.op(i)), Code::Exit => true, _ => false };
            match step.code {
                Code::Same => self.copy(i, &mut out, &mut jumps, &mut switches),
                Code::Nothing => {}
                Code::Exit => emit(&mut out, Op::CLDONE, 0, 0, 0, 0),
                Code::Jump(t) => { jumps.push((at, t)); emit(&mut out, Op::JMP, 0, 0, 0, 0); }
                Code::Constant(a, v) => emit(&mut out, Op::LDC, a, 0, b'I' as u16, v as u32 as u64),
                Code::Read(a, p) => emit(&mut out, Op::MOV, a, register[p], 0, 0),
                Code::Write(p, a, t) => {
                    let op = match t { b'Z' | b'B' => Op::I2B, b'C' => Op::I2C, b'S' => Op::I2S, _ => Op::MOV };
                    emit(&mut out, op, register[p], a, 0, 0);
                }
                Code::Create(k) => {
                    let site = &self.sites[k];
                    let values: Vec<usize> = match site.boxing {
                        Some(n) => { let b = &self.ir.boxes[n]; skip = b.end; vec![b.value] }
                        None if self.ir.op(i) == Op::MKLAM => self.ir.captures(i).iter().map(|c| c.0).collect(),
                        None => vec![],
                    };
                    for (f, p) in self.fields(k).enumerate() {
                        match values.get(f) {
                            Some(&v) if self.object(&state, v as u16).is_some() => {}
                            Some(&v) => emit(&mut out, Op::MOV, register[p], v as u16, 0, 0),
                            None => emit(&mut out, Op::LDC, register[p], 0, site.fields[f].1 as u16, 0),
                        }
                    }
                }
            }
            if out.ins.len() == at { continue; }
            out.closed.resize(out.ins.len(), false);
            out.closed[at] = !self.held(&state, &self.live[i]).is_empty();
            if (wanted || can_stop) && out.closed[at] { self.keep(i, at, &state, &register, &mut out); }
            wanted = false;
        }
        out.moved[len] = out.ins.len();
        for (at, t) in jumps {
            let d = out.moved[t] as i32 - at as i32;
            let x = &mut out.ins[at];
            if x.op == Op::GUARD as u16 || x.op == Op::GUARDV as u16 { x.b = d as u16; } else { x.u = x.u & 0xFFFF_FFFF | (d as u32 as u64) << 32; }
        }
        for (at, i) in switches {
            for t in table_targets(&out.ins[at]) { *t = out.moved[i.wrapping_add_signed(*t as isize)] as i32 - at as i32; }
        }
        for t in &mut self.ir.map { *t = out.moved[*t]; }
        if vm.trace > 1 {
            let m = &*self.ir.bodies[0].method;
            eprintln!("[jit] {}.{}: {} objects removed", text((*m.cls).name), text(m.name), self.remaining());
        }
        self.ir.ins = out.ins;
        self.ir.origin = out.origin;
        self.ir.body = out.body;
        self.ir.plans = out.plans;
        self.ir.closed = out.closed;
        self.ir.boxes.clear();
    }
    /// Copies an instruction with its arguments.
    unsafe fn copy(&self, i: usize, out: &mut Rewritten, jumps: &mut Vec<(usize, usize)>, switches: &mut Vec<(usize, usize)>) {
        let (at, next) = (out.ins.len(), self.ir.next(i));
        if self.ir.op(i).is_switch() { switches.push((at, i)); } else { self.ir.for_each_target(i, |t| jumps.push((at, t))); }
        out.ins.extend_from_slice(&self.ir.ins[i..next]);
        out.origin.extend_from_slice(&self.ir.origin[i..next]);
        out.body.extend_from_slice(&self.ir.body[i..next]);
    }
    /// Notes what an exit at old position `i`, now `at`, must build.
    unsafe fn keep(&self, i: usize, at: usize, s: &State, register: &[u16], out: &mut Rewritten) {
        let held = self.held(s, &self.live[i]);
        let index = |k: usize| held.iter().position(|&h| h == k).unwrap_or(0);
        let mut saved = vec![];
        let objects = held.iter().map(|&k| {
            let site = &self.sites[k];
            let fields = self.fields(k).zip(&site.fields).map(|(p, &(offset, t))| (offset, t, match s[p] {
                Object(k) => Source::Object(index(k)),
                _ => { saved.push(register[p] as usize); Source::Slot(self.ir.home[register[p] as usize]) }
            })).collect();
            Build { class: site.class, len: site.len.unwrap_or(0), boxed: site.boxing.is_some(), fields }
        }).collect();
        let slots = s[..self.vregs.len()].iter().enumerate().filter_map(|(p, k)| match k {
            Object(k) if has(&self.live[i], p) => Some((self.ir.home[self.vregs[p]], index(*k))),
            _ => None,
        }).collect();
        // The interpreter also runs the instructions that were removed: what they read must still be there.
        for (p, k) in s[..self.vregs.len()].iter().enumerate() {
            if has(&self.live[i], p) && !matches!(k, Object(_)) { saved.push(self.vregs[p]); }
        }
        // Compiled code is never freed, nor what it points to.
        out.plans.insert(at, (Box::leak(Box::new(Plan { objects, slots })), saved));
    }
}

#[derive(Default)]
struct Rewritten { ins: Vec<Ins>, origin: Vec<*mut Ins>, body: Vec<u8>, moved: Vec<usize>, plans: Plans, closed: Vec<bool> }
/// Per instruction that may stop: what to build, and the registers that needs.
pub type Plans = BTreeMap<usize, (*const Plan, Vec<usize>)>;

struct Step {
    /// Instruction reached by falling through.
    next: Option<usize>,
    targets: Vec<usize>,
    escaping: Vec<usize>,
    code: Code,
}
enum Code { Same, Nothing, Exit, Jump(usize), Constant(u16, i32), Read(u16, usize), Write(usize, u16, u8), Create(usize) }

fn may_exit(op: Op) -> bool {
    let harmless = matches!(op, Op::NOP | Op::MOV | Op::LDC | Op::GETS | Op::PUTS | Op::INEG | Op::LNEG | Op::FNEG | Op::DNEG | Op::DSQRT | Op::LCMP | Op::RET | Op::RETV)
        || op.within(Op::IADD, Op::IMUL).is_some() || op.within(Op::ISHL, Op::LMUL).is_some() || op.within(Op::LSHL, Op::DDIV).is_some() && op != Op::FREM
        || op.within(Op::I2L, Op::L2D).is_some() || op.within(Op::D2F, Op::I2S).is_some() || op.within(Op::IJEQ, Op::LSWITCH).is_some();
    !harmless
}
/// Instance fields of a class, inherited ones included.
unsafe fn fields_of(class: *mut Class) -> Vec<(u32, u8)> {
    let mut found = vec![];
    let mut k = class;
    while !k.is_null() {
        found.extend(Class::fields(k).iter().filter(|f| f.flags & ACC_STATIC == 0).map(|f| (f.off, desc_type(bytes(f.desc)).0)));
        k = (*k).sup;
    }
    found
}
