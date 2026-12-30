//! Green threads: monitors, scheduler, and the pseudo-frames threads start from.

use crate::class::{findm, non_null, symbol, throw};
use crate::cores::{self, hold, multi};
use crate::native::now_ns;
use crate::op::Op;
use crate::translate::NOREG;
use crate::vm::*;
use std::alloc::{alloc as raw_alloc, dealloc, Layout};
use std::ptr::null_mut;
use std::sync::atomic::Ordering::*;

/// Slots kept free above every thread's limit: small frames need no exact check.
const HEADROOM: usize = 2048;
const MAX_THREADS: usize = 4096; // thread ids are 12 bits in object headers

// ---- Monitors, stored in object headers

/// All threads, linked. Only used with the VM lock held.
static THREADS: Global<*mut Thread> = Global::new(null_mut());
pub fn threads() -> impl Iterator<Item = *mut Thread> {
    unsafe { std::iter::successors(non_null(*THREADS.get()), |&t| non_null((*t).next)) }
}

/// Header bits: how many more times the owner took the monitor, and whether a thread waits for it.
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub const OWNER: u32 = 0xFFF0_0000;
pub const LOCK_COUNT: u32 = 0xF_FFF8;
const ONCE: u32 = 8;
const CONTENDED: u32 = 4;
/// Attempts before a thread leaves its carrier to another one.
const SPINS: u32 = 60;

/// Takes a free monitor, `count` more times. Fails if it is not free.
unsafe fn try_lock(o: *mut Obj, id: u32, count: u32) -> bool {
    let word = Obj::lock_word(o);
    let mut v = word.load(Relaxed);
    while v >> 20 == 0 {
        match word.compare_exchange_weak(v, v | id << 20 | count, Acquire, Relaxed) { Ok(_) => return true, Err(now) => v = now }
    }
    false
}
/// Makes the owner wake up carriers when it unlocks. Returns false if there is no owner any more.
pub unsafe fn mark_contended(o: *mut Obj) -> bool {
    Obj::lock_word(o).try_update(Relaxed, Relaxed, |v| (v >> 20 != 0).then_some(v | CONTENDED)).is_ok()
}

/// Takes a monitor for the current thread. If another thread holds it, blocks and returns false;
/// the instruction runs again once the monitor is free.
pub unsafe fn lock(o: *mut Obj) -> bool {
    let me = &mut *vm.cur;
    if !multi() {
        // Nobody else can touch it: no need for slow atomic operations.
        match Obj::owner(o) {
            0 => (*o).lw |= me.id << 20,
            id if id == me.id => (*o).lw += ONCE,
            _ => return block(me, o),
        }
        return true;
    }
    if Obj::owner(o) == me.id {
        Obj::lock_word(o).fetch_add(ONCE, Relaxed);
        return true;
    }
    for _ in 0..SPINS {
        if try_lock(o, me.id, 0) { me.state = T_RUN; return true; }
        std::hint::spin_loop();
    }
    let _held = hold();
    loop {
        if try_lock(o, me.id, 0) { me.state = T_RUN; return true; }
        if mark_contended(o) { return block(me, o); }
    }
}
unsafe fn block(me: &mut Thread, o: *mut Obj) -> bool {
    me.wobj = o;
    me.state = T_BLOCKED;
    vm.resched = 1;
    false
}
/// Releases a monitor once. Returns false if the current thread does not hold it.
pub unsafe fn unlock(o: *mut Obj) -> bool {
    if Obj::owner(o) != (*vm.cur).id { return false; }
    if (*o).lw & LOCK_COUNT == 0 { release_all(o); }
    else if multi() { Obj::lock_word(o).fetch_sub(ONCE, Relaxed); }
    else { (*o).lw -= ONCE; }
    true
}
/// Releases a monitor of the current thread, whatever its depth. Returns the count to restore later.
pub unsafe fn release_all(o: *mut Obj) -> u32 {
    if !multi() {
        let count = (*o).lw & LOCK_COUNT;
        (*o).lw &= HEADER_FLAGS;
        return count;
    }
    // Only the "contended" bit can change meanwhile.
    let before = Obj::lock_word(o).fetch_and(HEADER_FLAGS, Release);
    if before & CONTENDED != 0 {
        let _held = hold();
        cores::wake();
    }
    before & LOCK_COUNT
}
/// Bits of the collector.
pub const HEADER_FLAGS: u32 = 3;

// ---- Thread creation

/// Code of the frame at the bottom of a stack: call the entry point, then end the thread.
/// Uncaught exceptions restart it at `UNCAUGHT`.
struct Base {
    code: [[Ins; 8]; 2], // main thread, other threads
    method: Method,
}
const UNCAUGHT: usize = 4;
const AFTER_UNCAUGHT: usize = 6;
static BASE: Global<Option<Base>> = Global::new(None);

pub unsafe fn init() {
    let method = |name: &[u8], desc: &[u8]| findm(vm.thread, symbol(name), symbol(desc)) as u64;
    let call = |op: Op, m: u64| Ins { op: op as u16, a: NOREG, b: 1, c: 1, u: m }; // argument list: register 0
    let args = Ins { op: 0, a: 0, b: 0, c: 0, u: 0 };
    let end = Ins { op: Op::THEND as u16, ..args };
    let uncaught = call(Op::INVS, method(b"uncaught", b"(Ljava/lang/Throwable;)V"));
    let code = |entry| [entry, args, end, end, uncaught, args, end, end];
    let zero: Method = std::mem::zeroed();
    let base = Method { cls: vm.thread, name: symbol(b"<base>"), desc: symbol(b"()V"), nregs: 2, ..zero };
    *BASE.get() = Some(Base { code: [code(call(Op::INVSC, 0)), code(call(Op::INVV, method(b"run", b"()V")))], method: base });
}
pub unsafe fn set_main(m: *mut Method) { if let Some(b) = BASE.get() { b.code[0][0].u = m as u64; } }
pub unsafe fn is_base(m: *mut Method) -> bool { BASE.get().as_mut().is_some_and(|b| std::ptr::eq(m, &b.method)) }

/// Where a base frame continues after an exception that nothing caught.
/// The flag says whether the uncaught handler must be called with the exception.
pub unsafe fn after_uncaught(pc: *mut Ins) -> (*mut Ins, bool) {
    let Some(b) = BASE.get() else { unreachable!() };
    let code = b.code.iter_mut().find(|c| c.as_ptr_range().contains(&(pc as *const Ins))).expect("pc of a base frame");
    let handling = pc >= &mut code[UNCAUGHT] as *mut Ins;
    (&mut code[if handling { AFTER_UNCAUGHT } else { UNCAUGHT }], !handling)
}

fn stack_layout(main: bool) -> Layout { Layout::array::<Val>(if main { 1 << 19 } else { 1 << 17 }).expect("constant size") }

static IDS: Global<[bool; MAX_THREADS]> = Global::new([false; MAX_THREADS]);

/// Creates a runnable thread for a java.lang.Thread, or the main thread if `o` is null.
/// Returns null with a pending exception when there are too many.
pub unsafe fn spawn(o: *mut Obj) -> *mut Thread {
    // Forget threads that have ended.
    let mut link = THREADS.get() as *mut *mut Thread;
    while !(*link).is_null() {
        let t = *link;
        if (*t).state == T_DEAD && t != vm.cur && !(*t).running {
            *link = (*t).next;
            IDS.get()[(*t).id as usize] = false;
            drop(Box::from_raw(t));
        } else {
            link = &raw mut (*t).next;
        }
    }
    let Some(id) = (1..MAX_THREADS).find(|&i| !IDS.get()[i]) else {
        throw("java/lang/OutOfMemoryError", Some("unable to create native thread"));
        return null_mut();
    };
    IDS.get()[id] = true;
    let main = o.is_null();
    let layout = stack_layout(main);
    // Left uninitialized, so untouched pages cost nothing.
    let stack = raw_alloc(layout) as *mut Val;
    if stack.is_null() { crate::fatal("out of memory"); }
    let Some(base) = BASE.get() else { unreachable!() };
    let r = stack.add(FRAME_HEADER);
    set_frame(r, &mut base.method, null_mut());
    set_frame_pc(r, base.code[!main as usize].as_mut_ptr());
    *r = Val::obj(o);
    *r.add(1) = Val::ZERO;
    let t = Box::into_raw(Box::new(Thread {
        next: *THREADS.get(), obj: o, exc: null_mut(), wobj: null_mut(),
        stack, limit: stack.add(layout.size() / size_of::<Val>() - HEADROOM), r,
        id: id as u32, cnt: 0, wake: 0, state: T_RUN, intr: 0, daemon: 0, running: false, inflated: 0,
    }));
    *THREADS.get() = t;
    t
}

/// Ends the current thread and wakes up those waiting in `join`.
pub unsafe fn finish_current(main: bool) {
    let _held = hold();
    let t = &mut *vm.cur;
    t.state = T_DEAD;
    dealloc(t.stack.cast(), stack_layout(main));
    t.stack = null_mut();
    for w in threads().filter(|&w| (*w).state == T_WAITING && (*w).wobj == t.obj) { (*w).state = T_RELOCK; }
    cores::wake();
}
pub unsafe fn is_main(pc: *mut Ins) -> bool { BASE.get().as_ref().is_some_and(|b| b.code[0].as_ptr_range().contains(&(pc as *const Ins))) }

// ---- Scheduling

pub enum Next {
    Run(*mut Thread),
    /// Nothing can run before this many milliseconds.
    Idle(i32),
    Deadlock,
    Finished,
}

/// Round robin from the thread after the current one, waking up those whose wait is over.
/// With the VM lock held.
pub unsafe fn schedule() -> Next {
    if !threads().any(|t| (*t).state != T_DEAD && (*t).daemon == 0) { return Next::Finished; }
    let after = non_null(vm.cur).and_then(|t| non_null((*t).next)).unwrap_or(*THREADS.get());
    let mut time = Time { now: 0, earliest: i64::MAX };
    let mut p = after;
    loop {
        if can_run(&mut *p, &mut time) { return Next::Run(p); }
        p = non_null((*p).next).unwrap_or(*THREADS.get());
        if p == after { break; }
    }
    let Time { now, earliest } = time;
    if earliest == i64::MAX { Next::Deadlock } else { Next::Idle(((earliest - now + 999_999) / 1_000_000).clamp(1, 1_000_000) as i32) }
}
/// Is some thread waiting for a carrier?
#[cfg(unix)]
pub unsafe fn any_ready() -> bool {
    let mut time = Time { now: 0, earliest: i64::MAX };
    threads().any(|t| can_run(&mut *t, &mut time))
}

/// The current time, read at most once, and when the next sleeping thread wakes up.
struct Time { now: i64, earliest: i64 }

/// Updates the state of a thread that is not on a carrier. Returns whether it can run.
unsafe fn can_run(t: &mut Thread, time: &mut Time) -> bool {
    if t.running { return false; }
    if matches!(t.state, T_SLEEP | T_WAITING) && t.wake != 0 {
        if time.now == 0 { time.now = now_ns(); }
        if time.now >= t.wake { t.state = if t.state == T_SLEEP { T_RUN } else { T_RELOCK } } else { time.earliest = time.earliest.min(t.wake); }
    }
    if t.state == T_BLOCKED && !mark_contended(t.wobj) {
        t.state = T_RUN;
        t.wobj = null_mut();
    }
    // Back from Object.wait: takes the monitor again, as many times as before.
    while t.state == T_RELOCK {
        if try_lock(t.wobj, t.id, t.cnt) {
            t.cnt = 0;
            t.wobj = null_mut();
            t.wake = 0;
            t.state = T_RUN;
        } else if mark_contended(t.wobj) { break; }
    }
    t.state == T_RUN
}
