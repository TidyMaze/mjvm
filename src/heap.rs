//! Heap: 64 KB blocks, one size class per block. Bump allocation, mark, lazy sweep.
//! Objects never move, so roots found in Java frames can be treated conservatively.

use crate::class;
use crate::vm::*;
use crate::cores::{carriers, multi};
use std::ptr::{null_mut, write_bytes};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Mutex, MutexGuard};

const BLOCK: usize = 65536;
const MAX_SMALL: usize = 32768;
/// Least amount allocated between two collections.
const MIN_GC: u64 = 24 << 20;
/// The same when almost nothing survives: collections are then nearly free, and memory used again
/// soon is still in the cache.
const MIN_GC_SMALL: u64 = 8 << 20;
const SMALL: u64 = 1 << 20;
/// Bytes given to threads since the last collection, and how many before the next one.
static ALLOCATED: AtomicU64 = AtomicU64::new(0);
static LIMIT: AtomicU64 = AtomicU64::new(MIN_GC);
static COLLECTIONS: AtomicU32 = AtomicU32::new(0);
pub fn is_due() -> bool { ALLOCATED.load(Relaxed) > LIMIT.load(Relaxed) }
/// How much a carrier zeroes at once.
const CHUNK: usize = 8192;
/// Counts bytes given to a thread. Carriers add up a few before they touch the shared counter.
unsafe fn count(bytes: u64) {
    let v = &mut *context();
    v.allocated += bytes;
    if v.allocated >= BLOCK as u64 { ALLOCATED.fetch_add(std::mem::take(&mut v.allocated), Relaxed); }
}
/// Collect as soon as possible.
pub fn demand() { ALLOCATED.store(u64::MAX / 2, Relaxed); }
pub fn allocated() -> u64 { ALLOCATED.load(Relaxed) }
pub fn collections() -> u32 { COLLECTIONS.load(Relaxed) }

/// Protects the list of blocks. Taken after the VM lock, never before.
static BLOCKS: Mutex<()> = Mutex::new(());
fn blocks_lock() -> Option<MutexGuard<'static, ()>> { multi().then(|| BLOCKS.lock().unwrap_or_else(|e| e.into_inner())) }

#[derive(Clone, Copy, PartialEq)]
enum Kind { Free, Small, Large, Tail }

#[derive(Clone, Copy)]
struct Block {
    size: u32, // small: bytes per object; large: number of blocks
    live: u32,
    kind: Kind,
    class: u8,
    swept: bool,
}
const FREE: Block = Block { size: 0, live: 0, kind: Kind::Free, class: 0, swept: false };

struct Heap {
    base: *mut u8,
    blocks: Vec<Block>,
    /// Blocks below this index have been used and may be dirty.
    high: usize,
    rover: usize,
    sizes: Vec<u32>,
    class_of: Vec<u8>, // by size / 16
    /// Next block to sweep, per size class.
    sweep: [usize; NSC],
    roots: Vec<*mut Obj>,
    marks: Vec<*mut Obj>,
    live_bytes: u64,
}
static HEAP: Global<Heap> = Global::new(Heap {
    base: null_mut(), blocks: Vec::new(), high: 0, rover: 0, sizes: Vec::new(), class_of: Vec::new(),
    sweep: [0; NSC], roots: Vec::new(), marks: Vec::new(), live_bytes: 0,
});

/// Zeroed memory that costs nothing until it is used.
#[cfg(unix)]
fn reserve(size: usize) -> Option<*mut u8> {
    let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE;
    let p = unsafe { libc::mmap(null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, flags, -1, 0) };
    (p != libc::MAP_FAILED).then_some(p.cast())
}
#[cfg(target_family = "wasm")]
fn reserve(size: usize) -> Option<*mut u8> {
    const PAGE: usize = 65536;
    let first = std::arch::wasm32::memory_grow(0, size.div_ceil(PAGE));
    (first != usize::MAX).then(|| (first * PAGE) as *mut u8)
}

pub fn init(max: u64) {
    unsafe {
        let h = HEAP.get();
        let n = max as usize / BLOCK + RESERVE;
        let p = reserve((n + 1) * BLOCK).unwrap_or_else(|| crate::fatal("cannot reserve the heap"));
        h.base = p.add(p.align_offset(BLOCK));
        h.blocks = vec![FREE; n];
        h.sizes = (1..=32).map(|i| i * 16).collect();
        for n in (2..=100).rev() {
            let s = (BLOCK as u32 / n) & !15;
            if s > h.sizes[h.sizes.len() - 1] * 9 / 8 && s as usize <= MAX_SMALL { h.sizes.push(s); }
        }
        h.class_of = (0..=MAX_SMALL / 16).map(|i| h.sizes.partition_point(|&s| (s as usize) < i * 16) as u8).collect();
    }
}

/// Size class for an object size, and the size it rounds to. None for large objects.
pub unsafe fn sizeclass(size: u32) -> Option<(usize, u32)> {
    let h = HEAP.get();
    let c = *h.class_of.get(size.div_ceil(16) as usize)? as usize;
    Some((c, h.sizes[c]))
}

/// Marked by the last collection, or allocated since.
unsafe fn is_live(o: *mut Obj) -> bool { !(*o).cls.is_null() && (*o).lw & 1 == vm.epoch }

/// Blocks kept for compiled code that must build objects before it can stop.
const RESERVE: usize = 8;
static URGENT: AtomicBool = AtomicBool::new(false);
/// Runs an allocation that cannot wait for a collection.
#[cfg(not(target_family = "wasm"))]
pub fn urgent(f: impl Fn() -> *mut Obj) -> *mut Obj {
    let mut o = f();
    if o.is_null() {
        URGENT.store(true, Relaxed);
        o = f();
        URGENT.store(false, Relaxed);
    }
    if o.is_null() { crate::fatal("out of memory"); }
    o
}

impl Heap {
    unsafe fn block_ptr(&self, i: usize) -> *mut u8 { self.base.add(i * BLOCK) }

    /// Finds `n` contiguous free blocks, and zeroes them if asked.
    unsafe fn take_blocks(&mut self, n: usize, zero: bool) -> Option<usize> {
        for from in [self.rover, 0] {
            let mut run = 0;
            for i in from..self.blocks.len() - if URGENT.load(Relaxed) { 0 } else { RESERVE } {
                run = if self.blocks[i].kind == Kind::Free { run + 1 } else { 0 };
                if run < n { continue; }
                let start = i + 1 - n;
                self.rover = i + 1;
                if zero && start < self.high { write_bytes(self.block_ptr(start), 0, ((i + 1).min(self.high) - start) * BLOCK); }
                self.high = self.high.max(i + 1);
                return Some(start);
            }
        }
        None
    }

    /// First unswept block of a size class at or after `i`.
    fn unswept(&self, c: usize, mut i: usize) -> usize {
        while i < self.high && !(self.blocks[i].kind == Kind::Small && self.blocks[i].class as usize == c && !self.blocks[i].swept) { i += 1; }
        i
    }

    /// Makes `vm.run[c]` point at the next stretch of free cells.
    unsafe fn next_run(&mut self, c: usize) -> bool {
        let r = &mut (*context()).run[c];
        let size = self.sizes[c] as usize;
        let cells = BLOCK / size * size;
        loop {
            if r.end < r.free {
                // Zeroed just before use, while it is still in the cache.
                let len = (CHUNK / size).max(1) * size;
                r.cur = r.end;
                r.end = r.cur.add(len).min(r.free);
                let len = r.end.offset_from(r.cur) as usize;
                write_bytes(r.cur, 0, len);
                count(len as u64);
                return true;
            }
            let mut p = r.end;
            while p < r.bend && is_live(p as *mut Obj) { p = p.add(size); }
            if p < r.bend {
                let mut q = p;
                while q < r.bend && !is_live(q as *mut Obj) { q = q.add(size); }
                r.end = p;
                r.free = q;
                continue;
            }
            let _blocks = blocks_lock();
            let i = self.unswept(c, self.sweep[c]);
            self.sweep[c] = i;
            if i < self.high {
                self.blocks[i].swept = true;
                r.cur = self.block_ptr(i);
                r.end = r.cur;
                r.free = r.cur;
                r.bend = r.cur.add(cells);
                continue;
            }
            let Some(b) = self.take_blocks(1, false) else { return false };
            self.blocks[b] = Block { size: size as u32, live: 0, kind: Kind::Small, class: c as u8, swept: true };
            r.cur = self.block_ptr(b);
            r.end = r.cur;
            r.free = r.cur.add(cells);
            r.bend = r.free;
        }
    }

    unsafe fn mark(&mut self, o: *mut Obj) {
        if o.is_null() || (*o).lw & 1 == vm.epoch { return; }
        (*o).lw ^= 1;
        let b = &mut self.blocks[(o as usize - self.base as usize) / BLOCK];
        b.live += 1;
        self.live_bytes += if b.kind == Kind::Small { b.size as u64 } else { b.size as u64 * BLOCK as u64 };
        if (*(*o).cls).kind != 0 { self.marks.push(o); }
    }

    unsafe fn drain(&mut self) {
        while let Some(o) = self.marks.pop() {
            let k = (*o).cls;
            if (*k).kind == 2 {
                for &e in Obj::slice::<*mut Obj>(o).iter() { self.mark(e); }
            } else {
                for &off in slice((*k).refs, (*k).nrefs).iter() { self.mark(*Obj::field::<*mut Obj>(o, off)); }
            }
        }
    }

    /// Marks a frame slot if it holds the exact address of an allocated object.
    unsafe fn mark_slot(&mut self, v: Val) {
        let (p, base) = (v.u as usize, self.base as usize);
        if p < base || p >= base + self.high * BLOCK || p & 15 != 0 { return; }
        let (b, off) = (self.blocks[(p - base) / BLOCK], (p - base) % BLOCK);
        let valid = match b.kind {
            Kind::Small => off % b.size as usize == 0 && off + b.size as usize <= BLOCK,
            Kind::Large => off == 0,
            _ => false,
        };
        if valid && !(*(p as *mut Obj)).cls.is_null() { self.mark(p as *mut Obj); }
    }

    /// Clears the class of every dead cell not reached by the lazy sweep yet.
    unsafe fn finish_sweep(&mut self) {
        for c in 0..self.sizes.len() {
            let size = self.sizes[c] as usize;
            let clear = |mut p: *mut u8, end: *mut u8| while p < end {
                if !is_live(p as *mut Obj) { (*(p as *mut Obj)).cls = null_mut(); }
                p = p.add(size);
            };
            // What carriers had not reached in the blocks they were sweeping, then the other blocks.
            for v in carriers() {
                let r = &mut (*v).run[c];
                // Not zeroed yet: whatever is there can look like an object.
                let mut p = r.end;
                while p < r.free { (*(p as *mut Obj)).cls = null_mut(); p = p.add(size); }
                clear(p, r.bend);
                *r = Run { cur: null_mut(), end: null_mut(), free: null_mut(), bend: null_mut() };
            }
            let mut i = self.unswept(c, self.sweep[c]);
            while i < self.high {
                clear(self.block_ptr(i), self.block_ptr(i).add(BLOCK / size * size));
                i = self.unswept(c, i + 1);
            }
            self.sweep[c] = 0;
        }
    }

    unsafe fn collect(&mut self) {
        self.finish_sweep();
        for b in &mut self.blocks[..self.high] { b.live = 0; }
        let epoch = vm.epoch ^ 1;
        for v in carriers() {
            (*v).epoch = epoch;
            (*v).allocated = 0;
        }
        COLLECTIONS.fetch_add(1, Relaxed);
        self.live_bytes = 0;

        for i in 0..self.roots.len() { self.mark(self.roots[i]); }
        class::for_each_root(|o| self.mark(o));
        for v in carriers() { self.mark((*v).exc); }
        for t in crate::thread::threads() {
            for o in [(*t).obj, (*t).exc, (*t).wobj] { self.mark(o); }
            if (*t).state != T_DEAD {
                let m = frame_method((*t).r);
                // A little more than the frame: it may be calling a native, whose arguments are above.
                let end = (*t).r.add((*m).nregs.max((*m).nslots) as usize + FRAME_HEADER + 8);
                let mut p = (*t).stack;
                while p < end { self.mark_slot(*p); p = p.add(1); }
                self.drain();
            }
        }
        self.drain();

        // Blocks without survivors go back to the pool at once, the others wait for the lazy sweep.
        let mut i = 0;
        while i < self.high {
            let b = self.blocks[i];
            match b.kind {
                Kind::Small if b.live > 0 => self.blocks[i].swept = false,
                Kind::Small => self.blocks[i] = FREE,
                Kind::Large if b.live == 0 => {
                    self.blocks[i..i + b.size as usize].fill(FREE);
                    i += b.size as usize - 1;
                }
                _ => {}
            }
            i += 1;
        }
        self.rover = 0;
        ALLOCATED.store(0, Relaxed);
        // Tracing costs as much as what is alive: collect less often when there is a lot.
        LIMIT.store(if self.live_bytes < SMALL { MIN_GC_SMALL } else { (self.live_bytes * 3).max(MIN_GC) }, Relaxed);
        if vm.trace != 0 { eprintln!("[gc {}] live {} KB", collections(), self.live_bytes >> 10); }
    }
}

/// Allocates a zeroed object, or returns null when the heap is full.
/// Never collects: only the interpreter does, at points where every root is in a frame.
pub unsafe fn alloc(k: *mut Class, size: u32) -> *mut Obj {
    let h = HEAP.get();
    let o;
    if size as usize <= MAX_SMALL {
        let c = *h.class_of.get_unchecked(size.div_ceil(16) as usize) as usize;
        let r = &mut (*context()).run[c];
        if r.cur >= r.end && !h.next_run(c) { return null_mut(); }
        o = r.cur as *mut Obj;
        r.cur = r.cur.add(*h.sizes.get_unchecked(c) as usize);
    } else {
        let n = (size as usize).div_ceil(BLOCK);
        let _blocks = blocks_lock();
        let Some(b) = h.take_blocks(n, true) else { return null_mut() };
        h.blocks[b..b + n].fill(Block { kind: Kind::Tail, ..FREE });
        h.blocks[b] = Block { size: n as u32, live: 0, kind: Kind::Large, class: 0, swept: true };
        o = h.block_ptr(b) as *mut Obj;
        count((n * BLOCK) as u64);
    }
    (*o).cls = k;
    (*o).lw = vm.epoch;
    o
}

/// Allocates an array. `acls` is the array class, not the element class.
pub unsafe fn newarr(acls: *mut Class, n: i32) -> *mut Obj {
    let size = DATA as u64 + ((n as u32 as u64) << (*acls).eshift);
    if size > 0xF000_0000 { return null_mut(); }
    let o = alloc(acls, size as u32);
    if !o.is_null() { (*o).len = n as u32; }
    o
}

pub unsafe fn gc() { HEAP.get().collect(); }

/// Keeps an object alive forever.
pub unsafe fn addroot(o: *mut Obj) { let _held = crate::cores::hold(); HEAP.get().roots.push(o); }
