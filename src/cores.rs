//! Several processor cores: Java threads are light, and run on a few system threads called carriers.
//!
//! Each carrier has its own `VM` structure, which the interpreter and compiled code use without locks.
//! Rare paths (loading classes, compiling, scheduling, most natives) take the VM lock. A collection stops
//! every carrier: they notice at calls, because their stack limit is lowered, and at the end of time slices.
//! Until a second Java thread starts there is a single carrier, and `MULTI` stays false: nothing is locked.

use crate::thread;
#[cfg(unix)]
use crate::thread::threads;
use crate::vm::*;
#[cfg(unix)]
use std::sync::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::*};

/// Are there, or may there soon be, several carriers? Never goes back to false.
static MULTI: AtomicBool = AtomicBool::new(false);
#[inline(always)]
pub fn multi() -> bool { cfg!(unix) && MULTI.load(Relaxed) }

/// Loop iterations between two checks that nobody waits for this carrier.
const SLICE_MULTI: i32 = 20_000;
/// How many of these before others get their turn.
const CHECKS: u8 = 10;
pub fn slice() -> i32 { if multi() { SLICE_MULTI } else { crate::interp::TIME_SLICE } }

/// Holds the VM lock, which a carrier can take several times.
#[must_use]
pub struct Held(bool);

#[cfg(target_family = "wasm")]
mod imp {
    use super::*;
    pub unsafe fn hold() -> Held { Held(false) }
    impl Drop for Held { fn drop(&mut self) { let _ = self.0; } }
    pub fn count() -> usize { 1 }
    pub unsafe fn wake() {}
    pub unsafe fn prepare() {}
    pub unsafe fn thread_started() {}
    pub unsafe fn help_if_needed() {}
    pub unsafe fn pause() {}
    pub unsafe fn wait_for_work(next: thread::Next) -> Option<i32> { Some(match next { thread::Next::Idle(ms) => ms, _ => -2 }) }
    pub unsafe fn collect() { crate::heap::gc(); }
    pub unsafe fn blocking<T>(f: impl FnOnce() -> T) -> T { f() }
    pub unsafe fn carriers() -> impl Iterator<Item = *mut VM> { std::iter::once(context()) }
    pub fn stopping() -> bool { false }
}
pub use imp::*;

#[cfg(unix)]
mod imp {
    use super::*;

    static LOCK: Mutex<()> = Mutex::new(());
    /// Anything happened: work to do, a carrier stopped, the end of a collection.
    static EVENT: Condvar = Condvar::new();
    /// A collection is waiting for the carriers to stop.
    static STOP: AtomicBool = AtomicBool::new(false);

    /// Protected by the lock.
    struct Carriers {
        all: Vec<*mut VM>,
        max: usize,
        /// Not running Java code: waiting for work, or inside a native that waits.
        idle: usize,
        away: usize,
    }
    static CARRIERS: Global<Carriers> = Global::new(Carriers { all: Vec::new(), max: 1, idle: 0, away: 0 });

    pub fn setup(max: usize) { unsafe { *CARRIERS.get() = Carriers { all: vec![context()], max: max.max(1), idle: 0, away: 0 }; } }
    pub fn count() -> usize { unsafe { CARRIERS.get().max } }
    pub unsafe fn carriers() -> impl Iterator<Item = *mut VM> { CARRIERS.get().all.iter().copied() }
    pub fn stopping() -> bool { STOP.load(Relaxed) }

    fn lock() -> std::sync::MutexGuard<'static, ()> { LOCK.lock().unwrap_or_else(|e| e.into_inner()) }

    pub unsafe fn hold() -> Held {
        if !multi() { return Held(false); }
        let v = &mut *context();
        if v.held == 0 { v.guard = Some(lock()); }
        v.held += 1;
        Held(true)
    }
    impl Drop for Held {
        fn drop(&mut self) {
            if !self.0 { return; }
            let v = unsafe { &mut *context() };
            v.held -= 1;
            if v.held == 0 { v.guard = None; }
        }
    }
    /// Lets the lock go until something happens, or for a while.
    unsafe fn wait(ms: Option<u64>) {
        let v = &mut *context();
        let Some(guard) = v.guard.take() else { return };
        v.guard = Some(match ms {
            None => EVENT.wait(guard).unwrap_or_else(|e| e.into_inner()),
            Some(ms) => EVENT.wait_timeout(guard, std::time::Duration::from_millis(ms)).unwrap_or_else(|e| e.into_inner()).0,
        });
    }

    /// Tells idle carriers that a thread can run. With the lock held.
    pub unsafe fn wake() { if CARRIERS.get().idle > 0 { EVENT.notify_all(); } }

    /// Before scheduling, with nothing locked: the only moment when locking may begin.
    pub unsafe fn prepare() {
        if !multi() && count() > 1 && threads().filter(|&t| (*t).state != T_DEAD).nth(1).is_some() {
            MULTI.store(true, SeqCst);
            (*context()).multi = true;
        }
    }
    /// A thread was just created: another core can run it at once.
    pub unsafe fn thread_started() {
        prepare();
        let _held = hold();
        help_if_needed();
    }
    /// Wakes up or starts a carrier if a thread waits for one. With the lock held.
    pub unsafe fn help_if_needed() {
        let c = CARRIERS.get();
        if !multi() || (c.idle == 0 && c.all.len() >= c.max) || !thread::any_ready() { return; }
        if c.idle > 0 { return EVENT.notify_all(); }
        let v = Box::into_raw(Box::new(VM::for_carrier(&*context())));
        c.all.push(v);
        let address = v as usize;
        // Return addresses of compiled code are there: enough for the deepest Java stack.
        let started = std::thread::Builder::new().stack_size(16 << 20).spawn(move || unsafe {
            set_context(address as *mut VM);
            crate::cli::drive()
        });
        if started.is_err() { c.all.pop(); c.max = c.all.len(); }
    }

    /// Waits for the end of a collection, if there is one. With the lock held once, and `cur.r` up to date.
    pub unsafe fn pause() {
        if stopping() {
            let c = CARRIERS.get();
            c.away += 1;
            EVENT.notify_all();
            while stopping() { wait(None); }
            c.away -= 1;
        }
        let v = &mut *context();
        if !v.cur.is_null() { v.limit = (*v.cur).limit; }
    }

    /// Nothing to run: waits. Returns what `interp::run` must return instead, if waiting is not for us.
    pub unsafe fn wait_for_work(next: thread::Next) -> Option<i32> {
        let ms = match next { thread::Next::Idle(ms) => Some(ms as u64), _ => None };
        if !multi() { return Some(ms.map_or(-2, |ms| ms as i32)); }
        let c = CARRIERS.get();
        let last = c.away + 1 == c.all.len();
        if last && ms.is_none() && c.idle == c.away { return Some(-2); }
        (*context()).cur = std::ptr::null_mut();
        if last { crate::native::flush(); }
        c.idle += 1;
        c.away += 1;
        if stopping() { EVENT.notify_all(); }
        wait(ms);
        while stopping() { wait(None); }
        c.idle -= 1;
        c.away -= 1;
        None
    }

    /// Collects, unless another carrier just did. Called by the interpreter, with `cur.r` up to date.
    pub unsafe fn collect() {
        let _held = hold();
        pause();
        if !crate::heap::is_due() { return; }
        if multi() {
            STOP.store(true, SeqCst);
            for v in carriers().filter(|&v| v != context()) { (&raw mut (*v).limit).write_volatile(std::ptr::null_mut()); }
            let c = CARRIERS.get();
            while c.away + 1 < c.all.len() { wait(None); }
        }
        crate::heap::gc();
        if multi() {
            STOP.store(false, SeqCst);
            EVENT.notify_all();
        }
    }

    /// Runs something that may wait for long, inside a native: others go on, collections included.
    pub unsafe fn blocking<T>(f: impl FnOnce() -> T) -> T {
        let v = &mut *context();
        if !multi() || v.held == 0 { return f(); }
        (*v.cur).r = v.r;
        let held = std::mem::take(&mut v.held);
        let c = CARRIERS.get();
        c.away += 1;
        EVENT.notify_all();
        v.guard = None;
        let result = f();
        v.guard = Some(lock());
        v.held = held;
        while stopping() { wait(None); }
        c.away -= 1;
        v.limit = (*v.cur).limit;
        result
    }
}

/// The time slice is over. Goes on with a new one if nothing special happened.
#[inline]
pub unsafe fn goes_on(v: &mut VM) -> bool {
    if !multi() || stopping() { return false; }
    v.checks += 1;
    if v.checks < CHECKS { v.budget = SLICE_MULTI; true } else { false }
}

/// Orders writes before a reference becomes visible to other threads. Free on x86.
#[inline(always)]
pub fn publish() { std::sync::atomic::fence(Release); }
