//! The interpreter: executes register code, unwinds exceptions, enters and leaves compiled code.
//!
//! Java frames live on each thread's own stack, never on the native one, so nothing here recurses
//! and a thread switch only changes `r` and `pc`.

// Java comparisons with NaN: "not less" is not "greater or equal", so negations must stay.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::class::*;
use crate::cores::{self, goes_on, hold, multi, publish};
use crate::heap::{self, addroot, alloc, newarr};
use crate::jit;
use crate::native::{concat, now_ns};
use crate::op::Op;
use crate::thread::{self, lock, unlock};
use crate::translate::{lambda_class, new_call_site, op_of, translate, Bootstrap, Pool, NOREG};
use crate::vm::*;
use std::ffi::c_int;
use std::ptr::null_mut;
use std::sync::atomic::{fence, Ordering::*};

/// Loop iterations a thread may run before others get their turn.
pub const TIME_SLICE: i32 = 200_000;

// ---- Operations shared with compiled code

/// An immediate operand, in the type of the other operand.
fn widen_like<T: From<i32>>(_: T, imm: i32) -> T { T::from(imm) }

unsafe fn dotted_name(k: *mut Class) -> String { text((*k).name).replace('/', ".") }
/// Argument registers of an instruction.
unsafe fn arg_regs<'a>(pc: *mut Ins) -> &'a [u16] { std::slice::from_raw_parts(pc.add(1) as *const u16, (*pc).b as usize) }

unsafe fn type_switch(o: *mut Obj, from: i32, labels: *const Val) -> i32 {
    if o.is_null() { return -1; }
    let count = (*labels).i;
    for i in from..count {
        let (kind, v) = ((*labels.add(1 + 2 * i as usize)).i, *labels.add(2 + 2 * i as usize));
        let class = (*o).cls;
        let matches = match kind {
            7 => is_a(class, v.p.cast()),
            3 if class == load_class(b"java/lang/Integer") => *Obj::field::<i32>(o, HDR) == v.i,
            3 if class == load_class(b"java/lang/Character") => *Obj::field::<u16>(o, HDR) as i32 == v.i,
            8 => class == vm.string && chars(o) == chars(v.a),
            _ => false,
        };
        if matches { return i; }
    }
    count
}

/// `is_a`, which compiled code will answer by itself the next time.
unsafe fn is_a_seen(k: *mut Class, t: *mut Class) -> bool {
    let yes = is_a(k, t);
    if yes { (&raw mut (*k).seen).write_volatile(t); }
    yes
}

/// Nested arrays for `new T[a][b]...`; null when the heap is full.
unsafe fn new_multi(k: *mut Class, lengths: &[i32]) -> *mut Obj {
    let a = newarr(k, lengths[0]);
    if a.is_null() || lengths.len() == 1 { return a; }
    for slot in Obj::slice::<*mut Obj>(a) {
        *slot = new_multi((*k).elem, &lengths[1..]);
        if slot.is_null() { return null_mut(); }
    }
    a
}

/// Object whose monitor a synchronized method holds.
unsafe fn sync_object(r: *mut Val) -> *mut Obj {
    let m = frame_method(r);
    if (*m).flags & ACC_STATIC != 0 { mirror((*m).cls) } else { (*r).a }
}

/// Runs an operation too long for inline code. Returns 0 when done, or 1 with nothing changed:
/// either an exception is pending, or the instruction must run again later (monitor taken, GC needed).
pub unsafe fn slowop(r: *mut Val, pc: *mut Ins) -> c_int {
    let i = &*pc;
    let (a, b, c) = (r.add(i.a as usize), r.add(i.b as usize), r.add(i.c as usize));
    let fail = |class: &str, msg: Option<&str>| { throw(class, msg); 1 };
    let allocated = |o: *mut Obj| {
        if !o.is_null() { *a = Val::obj(o); return 0; }
        // Collect and try again, unless that was just done.
        if heap::allocated() > 1 << 20 { heap::demand(); return 1; }
        fail("java/lang/OutOfMemoryError", Some("Java heap space"))
    };
    let order = |less: bool, equal: bool, unordered: i32| if less { -1 } else if equal { 0 } else { unordered };
    match op_of(i) {
        Op::NEW => return allocated(alloc(i.ptr(), (*i.ptr::<Class>()).isize)),
        Op::NEWARR if (*b).i < 0 => return fail("java/lang/NegativeArraySizeException", Some(&(*b).i.to_string())),
        Op::NEWARR => return allocated(newarr(i.ptr(), (*b).i)),
        Op::MULTI => {
            let lengths: Vec<i32> = arg_regs(pc).iter().map(|&x| (*r.add(x as usize)).i).collect();
            if let Some(n) = lengths.iter().find(|&&n| n < 0) { return fail("java/lang/NegativeArraySizeException", Some(&n.to_string())); }
            return allocated(new_multi(i.ptr(), &lengths));
        }
        Op::CAST => {
            let o = (*a).a;
            if !o.is_null() && !is_a_seen((*o).cls, i.ptr()) {
                return fail("java/lang/ClassCastException", Some(&format!("class {} cannot be cast to class {}", dotted_name((*o).cls), dotted_name(i.ptr()))));
            }
        }
        Op::INST => *a = Val::bool(!(*b).a.is_null() && is_a_seen((*(*b).a).cls, i.ptr())),
        Op::AST_A => {
            let (v, array) = ((*a).a, (*b).a);
            if !v.is_null() && !is_a_seen((*v).cls, (*(*array).cls).elem) { return fail("java/lang/ArrayStoreException", Some(&dotted_name((*v).cls))); }
            publish();
            *Obj::data::<*mut Obj>(array).add((*c).i as usize) = v;
        }
        Op::FREM => *a = Val::float((*b).f % (*c).f),
        Op::DREM => *a = Val::double((*b).d % (*c).d),
        Op::LCMP => *a = Val::int(order((*b).j < (*c).j, (*b).j == (*c).j, 1)),
        Op::FCMPL => *a = Val::int(-order((*c).f < (*b).f, (*b).f == (*c).f, 1)),
        Op::FCMPG => *a = Val::int(order((*b).f < (*c).f, (*b).f == (*c).f, 1)),
        Op::DCMPL => *a = Val::int(-order((*c).d < (*b).d, (*b).d == (*c).d, 1)),
        Op::DCMPG => *a = Val::int(order((*b).d < (*c).d, (*b).d == (*c).d, 1)),
        // `as` saturates and maps NaN to 0, exactly like Java.
        Op::F2I => *a = Val::int((*b).f as i32),
        Op::F2L => *a = Val::long((*b).f as i64),
        Op::D2I => *a = Val::int((*b).d as i32),
        Op::D2L => *a = Val::long((*b).d as i64),
        Op::MONIN | Op::MONOUT if (*a).a.is_null() => return fail("java/lang/NullPointerException", None),
        Op::MONIN => return !lock((*a).a) as c_int,
        Op::MONOUT => if !unlock((*a).a) { return fail("java/lang/IllegalMonitorStateException", None); },
        Op::SYNCIN => return !lock(sync_object(r)) as c_int,
        Op::SYNCOUT => { unlock(sync_object(r)); }
        Op::CONCAT => concat(r, pc),
        Op::MKLAM => {
            let k: *mut Class = i.ptr();
            let o = alloc(k, (*k).isize);
            if o.is_null() { return allocated(o); }
            let mut regs = pc.add(1) as *const u16;
            for f in Class::fields(k).iter() {
                let t = *f.desc as u8;
                // Little-endian: the low bytes of a slot are the value, whatever its size.
                std::ptr::copy_nonoverlapping(r.add(*regs as usize) as *const u8, Obj::field::<u8>(o, f.off), type_size(t) as usize);
                regs = regs.add(if matches!(t, b'J' | b'D') { 2 } else { 1 });
            }
            *a = Val::obj(o);
        }
        Op::TYPESW => *a = Val::int(type_switch((*b).a, (*c).i, i.ptr())),
        op => unreachable!("slowop {op:?}"),
    }
    0
}

// ---- Class initialization

enum Init {
    Done,
    /// Run this static initializer first, then the instruction again.
    Run(*mut Method),
    /// Another thread is at it: try again later.
    Wait,
    Failed,
}
unsafe fn initialize(k: *mut Class) -> Init {
    let c = &mut *k;
    let _held = hold();
    match c.state {
        C_DONE => return Init::Done,
        C_RUNNING if c.initby == vm.cur => return Init::Done,
        C_RUNNING => {
            vm.resched = 1;
            if multi() { std::thread::yield_now(); }
            return Init::Wait;
        }
        C_ERROR => { throw("java/lang/NoClassDefFoundError", Some(&format!("Could not initialize class {}", dotted_name(k)))); return Init::Failed; }
        _ => {}
    }
    if !c.sup.is_null() {
        match initialize(c.sup) { Init::Done => {} other => return other }
    }
    match Class::methods(k).iter_mut().find(|m| m.isclinit != 0) {
        None => { c.state = C_DONE; Init::Done }
        Some(m) => { c.state = C_RUNNING; c.initby = vm.cur; Init::Run(m) }
    }
}

// ---- Exceptions

/// Runs a native method on its arguments.
pub unsafe fn call_native(m: *mut Method, args: *mut Val) -> Val {
    let Some(native) = (*m).func else { unreachable!() };
    let _held = (*m).locked.then(|| hold());
    native(args)
}

/// Finds where the pending exception is handled, removing frames on the way.
/// Returns the frame and instruction to continue at.
unsafe fn unwind(mut r: *mut Val) -> (*mut Val, *mut Ins) {
    let mut x = std::mem::replace(&mut vm.exc, null_mut());
    loop {
        let m = frame_method(r);
        let pc = frame_pc(r);
        if thread::is_base(m) {
            let (pc, call_handler) = thread::after_uncaught(pc);
            if call_handler { (*r).a = x; }
            return (r, pc);
        }
        let at = *(*m).bpc.add(pc.offset_from((*m).ins) as usize);
        for (i, e) in slice((*m).ex, (*m).nex).iter().enumerate() {
            if at < e.start || at >= e.end { continue; }
            if e.ty != 0 {
                let k = cpclass((*m).cls, e.ty as c_int);
                if k.is_null() { vm.exc = null_mut(); continue; }
                if !is_a((*x).cls, k) { continue; }
            }
            (*r.add((*m).excreg as usize)).a = x;
            return (r, (*m).ins.offset(*(*m).ht.add(i) as isize));
        }
        if (*m).flags & ACC_SYNC != 0 { unlock(sync_object(r)); }
        if (*m).isclinit != 0 {
            (*(*m).cls).state = C_ERROR;
            if !is_a((*x).cls, load_class(b"java/lang/Error")) {
                vm.r = r;
                throw("java/lang/ExceptionInInitializerError", None);
                let cause = std::mem::replace(&mut x, std::mem::replace(&mut vm.exc, null_mut()));
                *Obj::field(x, (*find_field((*x).cls, "cause")).off) = cause;
            }
        }
        r = frame_prev(r);
    }
}

// ---- Main loop

/// What to do when the straight path from one instruction to the next is left.
enum Flow {
    /// Continue at `pc`.
    Next,
    /// A jump back was taken: count it, maybe switch thread or enter compiled code.
    Backedge,
    /// Call this method with the arguments of the current instruction.
    Call(*mut Method),
    /// Call it with arguments already in place in the new frame.
    Enter(*mut Method, *mut Val),
    /// A call returned: compiled code may take over.
    Resume,
    NativeDone(Val),
    Clinit(*mut Method),
    Compiled(jit::Entry),
    Throw,
    /// An operation could not complete: exception, or thread to suspend.
    Trap,
    Reschedule,
}

/// When `run` must return, or 0.
static SLICE_END: Global<i64> = Global::new(0);
/// For compiled code that does not count iterations itself: another thread is waiting, or the slice is over.
#[cfg(target_family = "wasm")]
pub unsafe fn should_yield() -> bool {
    let others = thread::threads().any(|t| t != vm.cur && (*t).state != T_DEAD);
    others || (*SLICE_END.get() != 0 && now_ns() >= *SLICE_END.get())
}

/// Mark of the instructions that access a volatile field, in `c`: its low byte can hold a type letter.
pub const VOLATILE: u16 = 0x100;
unsafe fn volatile(f: *mut Field) -> u16 { if (*f).flags & ACC_VOLATILE != 0 { VOLATILE } else { 0 } }
/// Register code of a method, or null before its first call.
#[inline(always)]
unsafe fn code_of(m: *mut Method) -> *mut Ins {
    let code = (&raw const (*m).ins).read_volatile();
    if cfg!(target_arch = "aarch64") { fence(Acquire); }
    code
}

/// Runs Java threads. Returns 0 when all have ended, -1 at the end of the time slice (`slice_ms`, 0 for none),
/// -2 on deadlock, or how many milliseconds to wait before anything can run.
pub unsafe fn run(slice_ms: i32) -> i32 {
    let mut r: *mut Val = null_mut();
    let mut pc: *mut Ins = null_mut();
    let mut m: *mut Method = null_mut();
    // State of this carrier: `vm`, looked up once.
    let cx = context();
    if slice_ms != 0 { *SLICE_END.get() = now_ns() + slice_ms as i64 * 1_000_000; }

    macro_rules! reg { ($n:expr) => { *r.add($n as usize) }; }
    macro_rules! a { () => { reg!((*pc).a) }; }
    macro_rules! b { () => { reg!((*pc).b) }; }
    macro_rules! c { () => { reg!((*pc).c) }; }
    macro_rules! save { () => { set_frame_pc(r, pc); (*cx).r = r; }; }

    let mut flow = Flow::Reschedule;
    loop {
        // Settle calls, returns, exceptions and thread switches.
        loop {
            flow = match flow {
                Flow::Next => break,

                Flow::Call(t) => {
                    let nr = r.add((*m).nregs as usize + FRAME_HEADER);
                    let regs = pc.add(1) as *const u16;
                    for i in 0..(*pc).b as usize { *nr.add(i) = reg!(*regs.add(i)); }
                    Flow::Enter(t, nr)
                }
                Flow::Enter(t, nr) => {
                    set_frame_pc(r, pc);
                    let callee = &mut *t;
                    if callee.func.is_some() {
                        (*cx).r = r;
                        flow = Flow::NativeDone(call_native(t, nr));
                        continue;
                    }
                    if code_of(t).is_null() {
                        if callee.code.is_null() {
                            (*cx).r = r;
                            throw("java/lang/AbstractMethodError", Some(&format!("{}.{}", dotted_name(callee.cls), text(callee.name))));
                            flow = Flow::Throw;
                            continue;
                        }
                        translate(t);
                    }
                    let top = nr.add(callee.nregs as usize);
                    let stop = top > (*cx).limit && top <= (*(*cx).cur).limit; // lowered: a collection waits for us
                    if top > (*cx).limit && !stop {
                        (*cx).r = r;
                        throw("java/lang/StackOverflowError", None);
                        flow = Flow::Throw;
                        continue;
                    }
                    set_frame(nr, t, r);
                    r = nr;
                    m = t;
                    pc = callee.ins;
                    if stop { set_frame_pc(r, pc); (*(*cx).cur).r = r; flow = Flow::Reschedule; continue; }
                    if jit::stays_cold(t) { break; }
                    match jit::on_call(t) { Some(e) => Flow::Compiled(e), None => Flow::Next }
                }
                Flow::NativeDone(v) => {
                    if !(*cx).exc.is_null() { flow = Flow::Throw; continue; }
                    if (*pc).a != NOREG { a!() = v; }
                    pc = pc.add(1 + (*pc).c as usize);
                    if (*cx).resched != 0 { set_frame_pc(r, pc); (*(*cx).cur).r = r; Flow::Reschedule } else { Flow::Resume }
                }
                Flow::Resume => match jit::entry_at(m, pc) { Some(e) => Flow::Compiled(e), None => Flow::Next },
                Flow::Backedge => {
                    (*cx).budget -= 1;
                    if (*cx).budget <= 0 && !goes_on(&mut *cx) { set_frame_pc(r, pc); (*(*cx).cur).r = r; Flow::Reschedule }
                    else { match jit::on_backedge(m, pc) { Some(e) => Flow::Compiled(e), None => Flow::Next } }
                }

                Flow::Clinit(t) => {
                    let nr = r.add((*m).nregs as usize + FRAME_HEADER);
                    if (*t).ins.is_null() { translate(t); }
                    if nr.add((*t).nregs as usize) > (*(*cx).cur).limit { throw("java/lang/StackOverflowError", None); flow = Flow::Throw; continue; }
                    set_frame(nr, t, r);
                    r = nr;
                    m = t;
                    pc = (*t).ins;
                    Flow::Next
                }

                Flow::Compiled(e) => match jit::run(e, m, r, pc) {
                    jit::Exit::Interpret => {
                        r = (*cx).r;
                        pc = (*cx).pc;
                        m = frame_method(r);
                        jit::on_exit(m, pc);
                        if (*cx).budget <= 0 && !goes_on(&mut *cx) { set_frame_pc(r, pc); (*(*cx).cur).r = r; Flow::Reschedule } else { Flow::Next }
                    }
                    jit::Exit::Enter => {
                        let nr = (*cx).r;
                        r = frame_prev(nr);
                        m = frame_method(r);
                        pc = frame_pc(r);
                        Flow::Enter(frame_method(nr), nr)
                    }
                    jit::Exit::Returned => {
                        r = (*cx).r;
                        m = frame_method(r);
                        pc = frame_pc(r);
                        if (*pc).a != NOREG { a!() = (*cx).ret; }
                        pc = pc.add(1 + (*pc).c as usize);
                        Flow::Resume
                    }
                    jit::Exit::Native => {
                        r = (*cx).r;
                        m = frame_method(r);
                        pc = frame_pc(r);
                        Flow::NativeDone((*cx).ret)
                    }
                    jit::Exit::Refused => Flow::Next,
                },

                Flow::Trap if (*cx).exc.is_null() => { (*(*cx).cur).r = r; Flow::Reschedule }
                Flow::Trap | Flow::Throw => {
                    (r, pc) = unwind(r);
                    m = frame_method(r);
                    if thread::is_base(m) { Flow::Next } else { Flow::Backedge }
                }

                Flow::Reschedule => {
                    (*cx).resched = 0;
                    cores::prepare();
                    let _held = hold();
                    cores::pause();
                    // From here on, another carrier can take this thread, or free it if it has ended.
                    if !(*cx).cur.is_null() { (*(*cx).cur).running = false; }
                    let t = loop {
                        match thread::schedule() {
                            thread::Next::Run(t) => break &mut *t,
                            thread::Next::Finished => return 0,
                            nothing => if let Some(result) = cores::wait_for_work(nothing) { crate::native::flush(); return result; }
                        }
                    };
                    t.running = true;
                    cores::help_if_needed();
                    (*cx).cur = t;
                    (*cx).me = t.id << 20;
                    (*cx).limit = t.limit;
                    (*cx).budget = cores::slice();
                    (*cx).checks = 0;
                    r = t.r;
                    m = frame_method(r);
                    pc = frame_pc(r);
                    if !t.exc.is_null() {
                        // Interrupted while waiting: the frame points after the call.
                        (*cx).exc = std::mem::replace(&mut t.exc, null_mut());
                        set_frame_pc(r, pc.sub(1));
                        Flow::Throw
                    } else if slice_ms != 0 && now_ns() > *SLICE_END.get() {
                        return -1;
                    } else {
                        Flow::Next
                    }
                }
            };
        }

        flow = loop {
            let op = op_of(&*pc);
            macro_rules! next { () => {{ pc = pc.add(1); continue; }}; }
            macro_rules! throw { ($class:literal, $msg:expr) => {{ save!(); throw(concat!("java/lang/", $class), $msg); break Flow::Throw; }}; }
            macro_rules! check { ($o:expr) => { if $o.is_null() { throw!("NullPointerException", None) } }; }
            macro_rules! slow { () => {{ save!(); if slowop(r, pc) != 0 { break Flow::Trap; } }}; }
            // The only places where a collection may start: every live reference is in a frame.
            macro_rules! gc_point { () => { if heap::is_due() { set_frame_pc(r, pc); (*(*cx).cur).r = r; cores::collect(); } }; }
            macro_rules! jump { ($cond:expr) => {{
                if $cond {
                    let d = (*pc).target();
                    pc = pc.offset(d as isize);
                    // 0: `while (true);` jumps to itself
                    if d <= 0 {
                        if (*cx).budget <= 1 || !jit::stays_cold(m) { break Flow::Backedge; }
                        (*cx).budget -= 1;
                    }
                    continue;
                }
                next!()
            }}; }
            // $v: field of the slot union, $x and $y: operands
            macro_rules! int { ($new:ident, $v:ident, |$x:ident, $y:ident| $e:expr) => {{ let ($x, $y) = (b!().$v, c!().$v); a!() = Val::$new($e); next!() }}; }
            macro_rules! imm { ($new:ident, $v:ident, |$x:ident, $y:ident| $e:expr) => {{ let $x = b!().$v; let $y = widen_like($x, (*pc).imm()); a!() = Val::$new($e); next!() }}; }
            macro_rules! unary { ($new:ident, $v:ident, |$x:ident| $e:expr) => {{ let $x = b!().$v; a!() = Val::$new($e); next!() }}; }
            macro_rules! divide { ($new:ident, $v:ident, $f:ident) => {{ let (x, y) = (b!().$v, c!().$v); if y == 0 { throw!("ArithmeticException", Some("/ by zero")) } a!() = Val::$new(x.$f(y)); next!() }}; }
            macro_rules! element { ($t:ty) => {{
                let o = b!().a;
                check!(o);
                let (i, n) = (c!().i as u32, (*o).len);
                if i >= n { throw!("ArrayIndexOutOfBoundsException", Some(&format!("Index {} out of bounds for length {n}", i as i32))) }
                Obj::data::<$t>(o).add(i as usize)
            }}; }
            macro_rules! load_element { ($t:ty, $new:ident, $as:ty) => {{ let p = element!($t); a!() = Val::$new(*p as $as); next!() }}; }
            macro_rules! store_element { ($t:ty, $v:ident) => {{ let p = element!($t); *p = a!().$v as $t; next!() }}; }
            // Around accesses to volatile fields.
            macro_rules! fence_load { () => { if (*pc).c & VOLATILE != 0 { fence(Acquire); } }; }
            macro_rules! before_store { () => { if (*pc).c & VOLATILE != 0 { fence(Release); } }; }
            macro_rules! after_store { () => { if (*pc).c & VOLATILE != 0 && multi() { fence(SeqCst); } }; }
            macro_rules! get { ($t:ty, $new:ident, $as:ty) => {{ let o = b!().a; check!(o); a!() = Val::$new(Obj::field::<$t>(o, (*pc).u as u32).read_volatile() as $as); fence_load!(); next!() }}; }
            macro_rules! put { ($t:ty, $v:ident) => {{ let o = b!().a; check!(o); before_store!(); Obj::field::<$t>(o, (*pc).u as u32).write_volatile(a!().$v as $t); after_store!(); next!() }}; }
            // Class named by the constant pool entry of an unresolved instruction.
            macro_rules! class { ($i:expr) => {{ let k = cpclass((*m).cls, $i as c_int); if k.is_null() { break Flow::Throw; } k }}; }
            macro_rules! init { ($k:expr) => { match initialize($k) { Init::Done => {} Init::Run(t) => break Flow::Clinit(t), Init::Wait => { (*(*cx).cur).r = r; break Flow::Reschedule; } Init::Failed => break Flow::Throw } }; }
            // Rewrites the current instruction, then runs it.
            macro_rules! resolve { ($op:expr, $payload:expr) => {{ let payload = $payload; Ins::resolve(pc, $op as u16, payload); (*m).exits += 1; continue; }}; }
            // Locks before that. Another thread may have been faster: runs the instruction as it is now.
            macro_rules! resolving { ($held:ident) => { save!(); let $held = hold(); if (*pc).op != op as u16 { continue; } }; }
            macro_rules! receiver { () => {{ let o = reg!(*(pc.add(1) as *const u16)).a; check!(o); o }}; }

            match op {
                Op::NOP => next!(),
                Op::MOV => { a!() = b!(); next!() }
                Op::LDC => { a!() = Val { u: (*pc).u }; next!() }

                Op::IADD => int!(int, i, |x, y| x.wrapping_add(y)), Op::IADDI => imm!(int, i, |x, y| x.wrapping_add(y)),
                Op::ISUB => int!(int, i, |x, y| x.wrapping_sub(y)), Op::ISUBI => imm!(int, i, |x, y| x.wrapping_sub(y)),
                Op::IMUL => int!(int, i, |x, y| x.wrapping_mul(y)), Op::IMULI => imm!(int, i, |x, y| x.wrapping_mul(y)),
                Op::IAND => int!(int, i, |x, y| x & y), Op::IANDI => imm!(int, i, |x, y| x & y),
                Op::IOR => int!(int, i, |x, y| x | y), Op::IORI => imm!(int, i, |x, y| x | y),
                Op::IXOR => int!(int, i, |x, y| x ^ y), Op::IXORI => imm!(int, i, |x, y| x ^ y),
                Op::LADD => int!(long, j, |x, y| x.wrapping_add(y)), Op::LADDI => imm!(long, j, |x, y| x.wrapping_add(y)),
                Op::LSUB => int!(long, j, |x, y| x.wrapping_sub(y)), Op::LSUBI => imm!(long, j, |x, y| x.wrapping_sub(y)),
                Op::LMUL => int!(long, j, |x, y| x.wrapping_mul(y)), Op::LMULI => imm!(long, j, |x, y| x.wrapping_mul(y)),
                Op::LAND => int!(long, j, |x, y| x & y), Op::LANDI => imm!(long, j, |x, y| x & y),
                Op::LOR => int!(long, j, |x, y| x | y), Op::LORI => imm!(long, j, |x, y| x | y),
                Op::LXOR => int!(long, j, |x, y| x ^ y), Op::LXORI => imm!(long, j, |x, y| x ^ y),
                // Shift counts are ints even for longs; Rust's wrapping shifts mask them like Java.
                Op::ISHL => { a!() = Val::int(b!().i.wrapping_shl(c!().i as u32)); next!() }
                Op::ISHR => { a!() = Val::int(b!().i.wrapping_shr(c!().i as u32)); next!() }
                Op::IUSHR => { a!() = Val::int((b!().i as u32).wrapping_shr(c!().i as u32) as i32); next!() }
                Op::LSHL => { a!() = Val::long(b!().j.wrapping_shl(c!().i as u32)); next!() }
                Op::LSHR => { a!() = Val::long(b!().j.wrapping_shr(c!().i as u32)); next!() }
                Op::LUSHR => { a!() = Val::long((b!().j as u64).wrapping_shr(c!().i as u32) as i64); next!() }
                Op::ISHLI => { a!() = Val::int(b!().i.wrapping_shl((*pc).imm() as u32)); next!() }
                Op::ISHRI => { a!() = Val::int(b!().i.wrapping_shr((*pc).imm() as u32)); next!() }
                Op::IUSHRI => { a!() = Val::int((b!().i as u32).wrapping_shr((*pc).imm() as u32) as i32); next!() }
                Op::LSHLI => { a!() = Val::long(b!().j.wrapping_shl((*pc).imm() as u32)); next!() }
                Op::LSHRI => { a!() = Val::long(b!().j.wrapping_shr((*pc).imm() as u32)); next!() }
                Op::LUSHRI => { a!() = Val::long((b!().j as u64).wrapping_shr((*pc).imm() as u32) as i64); next!() }
                Op::IDIV => divide!(int, i, wrapping_div), Op::IREM => divide!(int, i, wrapping_rem),
                Op::LDIV => divide!(long, j, wrapping_div), Op::LREM => divide!(long, j, wrapping_rem),
                // The translator never emits a zero constant here.
                Op::IDIVI => imm!(int, i, |x, y| x.wrapping_div(y)), Op::IREMI => imm!(int, i, |x, y| x.wrapping_rem(y)),
                Op::LDIVI => imm!(long, j, |x, y| x.wrapping_div(y)), Op::LREMI => imm!(long, j, |x, y| x.wrapping_rem(y)),

                Op::FADD => int!(float, f, |x, y| x + y), Op::FSUB => int!(float, f, |x, y| x - y), Op::FMUL => int!(float, f, |x, y| x * y), Op::FDIV => int!(float, f, |x, y| x / y),
                Op::DADD => int!(double, d, |x, y| x + y), Op::DSUB => int!(double, d, |x, y| x - y), Op::DMUL => int!(double, d, |x, y| x * y), Op::DDIV => int!(double, d, |x, y| x / y),
                Op::INEG => unary!(int, i, |x| x.wrapping_neg()), Op::LNEG => unary!(long, j, |x| x.wrapping_neg()), Op::FNEG => unary!(float, f, |x| -x), Op::DNEG => unary!(double, d, |x| -x),
                Op::DSQRT => unary!(double, d, |x| x.sqrt()),
                Op::I2L => unary!(long, i, |x| x as i64), Op::I2F => unary!(float, i, |x| x as f32), Op::I2D => unary!(double, i, |x| x as f64),
                Op::L2I => unary!(int, j, |x| x as i32), Op::L2F => unary!(float, j, |x| x as f32), Op::L2D => unary!(double, j, |x| x as f64),
                Op::F2I => unary!(int, f, |x| x as i32), Op::F2L => unary!(long, f, |x| x as i64), Op::F2D => unary!(double, f, |x| x as f64),
                Op::D2I => unary!(int, d, |x| x as i32), Op::D2L => unary!(long, d, |x| x as i64), Op::D2F => unary!(float, d, |x| x as f32),
                Op::I2B => unary!(int, i, |x| x as i8 as i32), Op::I2C => unary!(int, i, |x| x as u16 as i32), Op::I2S => unary!(int, i, |x| x as i16 as i32),
                Op::LCMP | Op::FCMPL | Op::FCMPG | Op::DCMPL | Op::DCMPG | Op::FREM | Op::DREM | Op::TYPESW => { slowop(r, pc); next!() }

                Op::IJEQ => jump!(a!().i == b!().i), Op::IJNE => jump!(a!().i != b!().i), Op::IJLT => jump!(a!().i < b!().i),
                Op::IJGE => jump!(a!().i >= b!().i), Op::IJGT => jump!(a!().i > b!().i), Op::IJLE => jump!(a!().i <= b!().i),
                Op::IJEQI => jump!(a!().i == (*pc).imm()), Op::IJNEI => jump!(a!().i != (*pc).imm()), Op::IJLTI => jump!(a!().i < (*pc).imm()),
                Op::IJGEI => jump!(a!().i >= (*pc).imm()), Op::IJGTI => jump!(a!().i > (*pc).imm()), Op::IJLEI => jump!(a!().i <= (*pc).imm()),
                Op::LJEQ => jump!(a!().j == b!().j), Op::LJNE => jump!(a!().j != b!().j), Op::LJLT => jump!(a!().j < b!().j),
                Op::LJGE => jump!(a!().j >= b!().j), Op::LJGT => jump!(a!().j > b!().j), Op::LJLE => jump!(a!().j <= b!().j),
                Op::LJEQI => jump!(a!().j == (*pc).imm() as i64), Op::LJNEI => jump!(a!().j != (*pc).imm() as i64), Op::LJLTI => jump!(a!().j < (*pc).imm() as i64),
                Op::LJGEI => jump!(a!().j >= (*pc).imm() as i64), Op::LJGTI => jump!(a!().j > (*pc).imm() as i64), Op::LJLEI => jump!(a!().j <= (*pc).imm() as i64),
                Op::FJLT => jump!(a!().f < b!().f), Op::FJNLT => jump!(!(a!().f < b!().f)), Op::FJLE => jump!(a!().f <= b!().f),
                Op::FJNLE => jump!(!(a!().f <= b!().f)), Op::FJEQ => jump!(a!().f == b!().f), Op::FJNE => jump!(a!().f != b!().f),
                Op::DJLT => jump!(a!().d < b!().d), Op::DJNLT => jump!(!(a!().d < b!().d)), Op::DJLE => jump!(a!().d <= b!().d),
                Op::DJNLE => jump!(!(a!().d <= b!().d)), Op::DJEQ => jump!(a!().d == b!().d), Op::DJNE => jump!(a!().d != b!().d),
                Op::AJEQ => jump!(a!().a == b!().a), Op::AJNE => jump!(a!().a != b!().a),
                Op::AJNULL => jump!(a!().a.is_null()), Op::AJNNULL => jump!(!a!().a.is_null()),
                Op::JMP => jump!(true),
                Op::TSWITCH | Op::LSWITCH => {
                    let s: *const i32 = (*pc).ptr();
                    let (count, v) = (*s.add(1) as u32, a!().i);
                    let mut d = *s.add(2);
                    if (*pc).op == Op::TSWITCH as u16 {
                        let i = v.wrapping_sub(*s) as u32;
                        if i < count { d = *s.add(3 + i as usize); }
                    } else {
                        let cases = std::slice::from_raw_parts(s.add(3) as *const [i32; 2], count as usize);
                        if let Ok(i) = cases.binary_search_by_key(&v, |c| c[0]) { d = cases[i][1]; }
                    }
                    pc = pc.offset(d as isize);
                    if d < 0 { break Flow::Backedge; }
                }

                Op::ARRLEN => { let o = b!().a; check!(o); a!() = Val::int((*o).len as i32); next!() }
                Op::ALD_B => load_element!(i8, int, i32), Op::ALD_C => load_element!(u16, int, i32), Op::ALD_S => load_element!(i16, int, i32), Op::ALD_I => load_element!(i32, int, i32),
                Op::ALD_J => load_element!(i64, long, i64), Op::ALD_F => load_element!(f32, float, f32), Op::ALD_D => load_element!(f64, double, f64), Op::ALD_A => load_element!(*mut Obj, obj, *mut Obj),
                Op::AST_B => store_element!(i8, i), Op::AST_C => store_element!(u16, i), Op::AST_S => store_element!(i16, i), Op::AST_I => store_element!(i32, i),
                Op::AST_J => store_element!(i64, j), Op::AST_F => store_element!(f32, f), Op::AST_D => store_element!(f64, d),
                Op::AST_A => {
                    let p = element!(*mut Obj);
                    let (v, elem) = (a!().a, (*(*b!().a).cls).elem);
                    if v.is_null() || (*v).cls == elem || elem == (*cx).object { publish(); *p = v; } else { slow!(); }
                    next!()
                }
                Op::GETF_B => get!(i8, int, i32), Op::GETF_C => get!(u16, int, i32), Op::GETF_S => get!(i16, int, i32), Op::GETF_I => get!(i32, int, i32),
                Op::GETF_J => get!(i64, long, i64), Op::GETF_F => get!(f32, float, f32), Op::GETF_D => get!(f64, double, f64), Op::GETF_A => get!(*mut Obj, obj, *mut Obj),
                Op::PUTF_B => put!(i8, i), Op::PUTF_C => put!(u16, i), Op::PUTF_S => put!(i16, i), Op::PUTF_I => put!(i32, i),
                Op::PUTF_J => put!(i64, j), Op::PUTF_F => put!(f32, f), Op::PUTF_D => put!(f64, d),
                Op::PUTF_A => { publish(); put!(*mut Obj, a) }
                Op::GETS => { a!() = (*pc).ptr::<Val>().read_volatile(); fence_load!(); next!() }
                Op::PUTS => { publish(); (*pc).ptr::<Val>().write_volatile(a!()); after_store!(); next!() }

                Op::NEW => {
                    gc_point!();
                    let k: *mut Class = (*pc).ptr();
                    let o = alloc(k, (*k).isize);
                    if o.is_null() { slow!(); } else { a!() = Val::obj(o); }
                    next!()
                }
                Op::NEWARR => { gc_point!(); slow!(); next!() }
                Op::CAST => { let o = a!().a; if !o.is_null() && (*o).cls != (*pc).ptr() { slow!(); } next!() }
                Op::INST => { let o = b!().a; a!() = Val::bool(!o.is_null() && is_a((*o).cls, (*pc).ptr())); next!() }
                Op::MONIN | Op::MONOUT | Op::SYNCIN | Op::SYNCOUT => { slow!(); next!() }
                Op::CONCAT | Op::MKLAM | Op::MULTI => { gc_point!(); slow!(); pc = pc.add(1 + (*pc).c as usize); }

                // ---- Calls
                Op::INVS => break Flow::Call((*pc).ptr()),
                Op::INVSP => { receiver!(); break Flow::Call((*pc).ptr()); }
                Op::INVV => { let o = receiver!(); break Flow::Call(*(*(*o).cls).vt.add((*(*pc).ptr::<Method>()).vidx as usize)); }
                Op::INVI => {
                    let k = (*receiver!()).cls;
                    let site: *mut ICall = (*pc).ptr();
                    let t = if (*site).e[0].k == k { (*site).e[0].m } else { icfind(site, k) };
                    if t.is_null() { throw!("IncompatibleClassChangeError", Some(&text((*(*site).im).name))) }
                    break Flow::Call(t);
                }
                Op::RET | Op::RETV => {
                    let v = if (*pc).op == Op::RETV as u16 { a!() } else { Val::ZERO };
                    r = frame_prev(r);
                    m = frame_method(r);
                    pc = frame_pc(r);
                    if (*pc).a != NOREG { a!() = v; }
                    pc = pc.add(1 + (*pc).c as usize);
                    if !(*m).jmap.is_null() { break Flow::Resume; }
                }
                Op::THROW => { let o = a!().a; check!(o); set_frame_pc(r, pc); (*cx).exc = o; break Flow::Throw; }
                Op::CLDONE => {
                    let _held = hold();
                    (*(*m).cls).state = C_DONE;
                    (*(*m).cls).initby = null_mut();
                    r = frame_prev(r);
                    m = frame_method(r);
                    pc = frame_pc(r);
                }
                Op::THEND => { thread::finish_current(thread::is_main(pc)); break Flow::Reschedule; }

                // ---- First execution: resolve names, then turn into the fast form
                Op::RGETS | Op::RPUTS => {
                    resolving!(_held);
                    let pool = Pool((*(*m).cls).cp);
                    let i = (*pc).imm() as usize;
                    let (name, desc) = pool.member(i);
                    let f = findf(class!(pool.at(i).x), name, desc);
                    if f.is_null() { throw!("NoSuchFieldError", Some(&text(name))) }
                    init!((*f).cls);
                    let read = (*pc).op == Op::RGETS as u16;
                    if (*(*f).cls).state == C_DONE { (*pc).c |= volatile(f); resolve!(if read { Op::GETS } else { Op::PUTS }, &raw mut (*f).sv as u64) }
                    // Still inside the static initializer: other threads must keep waiting for it.
                    if read { a!() = (*f).sv; } else { (*f).sv = a!(); }
                    next!()
                }
                Op::RGETF | Op::RPUTF => {
                    resolving!(_held);
                    let pool = Pool((*(*m).cls).cp);
                    let i = (*pc).imm() as usize;
                    let (name, desc) = pool.member(i);
                    let f = findf(class!(pool.at(i).x), name, desc);
                    if f.is_null() { throw!("NoSuchFieldError", Some(&text(name))) }
                    let family = if (*pc).op == Op::RGETF as u16 { Op::GETF_B } else { Op::PUTF_B };
                    (*pc).c |= volatile(f);
                    resolve!(family.plus(type_index(bytes((*f).desc)[0])), (*f).off as u64)
                }
                Op::RNEW => {
                    resolving!(_held);
                    let k = if (*pc).b != 0 { (*pc).ptr() } else { class!((*pc).imm()) };
                    if (*k).flags & (ACC_ABSTRACT | ACC_INTERFACE) != 0 { throw!("InstantiationError", Some(&text((*k).name))) }
                    init!(k);
                    if (*k).state == C_DONE { resolve!(Op::NEW, k as u64) }
                    gc_point!();
                    a!() = Val::obj(alloc(k, (*k).isize));
                    next!()
                }
                Op::RNEWARR => { resolving!(_held); let k = class!((*pc).imm()); resolve!(Op::NEWARR, arrayof(k) as u64) }
                Op::RMULTI => { resolving!(_held); let k = class!((*pc).imm()); resolve!(Op::MULTI, k as u64) }
                Op::RCAST => { if a!().a.is_null() { next!() } resolving!(_held); let k = class!((*pc).imm()); resolve!(Op::CAST, k as u64) }
                Op::RINST => { resolving!(_held); let k = class!((*pc).imm()); resolve!(Op::INST, k as u64) }
                Op::RCLS => { resolving!(_held); let k = class!((*pc).imm()); resolve!(Op::LDC, mirror(k) as u64) }
                Op::RINV => {
                    resolving!(_held);
                    let pool = Pool((*(*m).cls).cp);
                    let (i, opcode) = ((*pc).imm() as usize, (*pc).target());
                    let (name, desc) = pool.member(i);
                    let k = class!(pool.at(i).x);
                    let t = findm(if (*k).elem.is_null() { k } else { (*cx).object }, name, desc);
                    if t.is_null() { throw!("NoSuchMethodError", Some(&format!("{}.{}{}", dotted_name(k), text(name), text(desc)))) }
                    let fixed = (*t).flags & (ACC_PRIVATE | ACC_FINAL) != 0 || (*(*t).cls).flags & ACC_FINAL != 0;
                    match opcode {
                        184 => resolve!(Op::INVSC, t as u64), // invokestatic
                        183 => resolve!(Op::INVSP, t as u64), // invokespecial
                        _ if fixed => resolve!(Op::INVSP, t as u64),
                        _ if (*(*t).cls).flags & ACC_INTERFACE != 0 => resolve!(Op::INVI, new_call_site(t) as u64),
                        _ => resolve!(Op::INVV, t as u64),
                    }
                }
                Op::INVSC => {
                    resolving!(_held);
                    let t: *mut Method = (*pc).ptr();
                    init!((*t).cls);
                    if (*(*t).cls).state == C_DONE { Ins::resolve(pc, Op::INVS as u16, t as u64); (*m).exits += 1; }
                    break Flow::Call(t);
                }
                Op::RINDY => {
                    resolving!(_held);
                    let host = (*m).cls;
                    let pool = Pool((*host).cp);
                    let i = (*pc).imm() as usize;
                    let (name, desc) = pool.member(i);
                    let k = lambda_class(host, name, desc, Bootstrap::get(host, pool.at(i).x as usize));
                    if k.is_null() { break Flow::Throw; }
                    if (*pc).b != 0 { resolve!(Op::MKLAM, k as u64) }
                    // Nothing captured: one instance is enough.
                    let o = alloc(k, (*k).isize);
                    addroot(o);
                    (*pc).c = b'A' as u16;
                    resolve!(Op::LDC, o as u64)
                }
                Op::GCHK | Op::GUARD | Op::GUARDV | Op::GETCLS => unreachable!("only in compiled code"),
            }
        };
    }
}

/// Loads the core classes and prepares the main thread. The error is ready to be shown.
pub unsafe fn boot(main: &str, args: &[String]) -> Result<(), String> {
    now_ns(); // starts the clock
    jit::init();
    let offset = |k: *mut Class, name: &str| (*find_field(k, name)).off;
    vm.object = load_class(b"java/lang/Object");
    vm.string = load_class(b"java/lang/String");
    vm.chars = load_class(b"[C");
    vm.oval = offset(vm.string, "value");
    vm.class_c = load_class(b"java/lang/Class");
    vm.ocptr = offset(vm.class_c, "ptr");
    vm.throwable = load_class(b"java/lang/Throwable");
    vm.omsg = offset(vm.throwable, "message");
    vm.otrace = offset(vm.throwable, "trace");
    vm.thread = load_class(b"java/lang/Thread");
    thread::init();

    let k = load_class(main.replace('.', "/").as_bytes());
    if k.is_null() { return Err(format!("cannot load class {main}: {}", to_rust(*Obj::field(vm.exc, vm.omsg)))); }
    let m = findm(k, symbol(b"main"), symbol(b"([Ljava/lang/String;)V"));
    if m.is_null() || (*m).flags & ACC_STATIC == 0 { return Err(format!("no static main(String[]) in {main}")); }
    thread::set_main(m);
    let t = &mut *thread::spawn(null_mut());
    let o = alloc(vm.thread, (*vm.thread).isize);
    *Obj::field(o, offset(vm.thread, "name")) = intern(string("main"));
    *Obj::field::<u8>(o, offset(vm.thread, "started")) = 1;
    t.obj = o;
    *t.r = Val::obj(crate::native::string_array(args));
    Ok(())
}
