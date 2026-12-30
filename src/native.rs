//! Native methods: the strict minimum, everything else in the library is Java (see `lib/`).
//!
//! A native receives its arguments as frame slots (long and double take two) and returns one value.
//! It may allocate freely: collections only happen in the interpreter, between instructions.

use crate::class::*;
use crate::cores::{self, blocking, publish};
use crate::heap::{alloc, newarr};
use crate::io;
use crate::thread::{release_all, spawn, threads};
use crate::vm::*;
use std::ffi::{c_char, c_int};
use std::ptr::null_mut;
use std::sync::atomic::{fence, AtomicI16, AtomicI32, AtomicI64, AtomicI8, AtomicPtr, Ordering::SeqCst};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ---- Output, buffered: flushed when full, before reads and pauses, and at exit

static OUT: Global<Vec<u8>> = Global::new(Vec::new());
pub fn flush() {
    let out = unsafe { OUT.get() };
    io::print(1, out);
    out.clear();
}
fn write_out(fd: i32, b: &[u8]) {
    if fd == 2 {
        flush();
        io::print(2, b);
        return;
    }
    let out = unsafe { OUT.get() };
    out.extend_from_slice(b);
    if out.len() > 1 << 16 { flush(); }
}
// ---- Time

pub fn now_ns() -> i64 {
    static START: Global<Option<Instant>> = Global::new(None);
    // Never 0: a zero wake-up time means "no timeout".
    unsafe { START.get().get_or_insert_with(Instant::now).elapsed().as_nanos() as i64 + 1 }
}
fn wake_after(ms: i64) -> i64 { now_ns().saturating_add(ms.saturating_mul(1_000_000)) }

// ---- Numbers to text, following the Java rules

/// Splits scientific notation into its digits and exponent.
fn split(s: &str) -> (Vec<u8>, i32) {
    let (m, e) = s.split_once('e').unwrap_or((s, "0"));
    (m.bytes().filter(|&c| c != b'.').collect(), e.parse().unwrap_or(0))
}
/// Shortest decimal digits that read back as the same number, and the decimal exponent.
/// Among candidates of that length, Java wants the closest one and Rust does not always give it
/// (17479.0625f is 17479.062, not .063), so the digits are rounded again at that length.
/// Java also never settles for fewer than two digits: 4.9E-324, not 5E-324.
macro_rules! shortest {
    ($name:ident, $t:ty) => {
        fn $name(d: $t) -> (Vec<u8>, i32) {
            let short = format!("{d:e}");
            let decimals = split(&short).0.len().max(2) - 1;
            let closest = format!("{d:.decimals$e}");
            let same = closest.parse::<$t>() == Ok(d);
            let (mut digits, exp) = split(if same { &closest } else { &short });
            while digits.len() > 1 && digits.last() == Some(&b'0') { digits.pop(); }
            (digits, exp)
        }
    };
}
shortest!(digits64, f64);
shortest!(digits32, f32);

/// Double.toString / Float.toString.
fn java_float(x: f64, get: impl Fn() -> (Vec<u8>, i32)) -> String {
    if x.is_nan() { return "NaN".into(); }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    if x.is_infinite() { return format!("{sign}Infinity"); }
    if x == 0.0 { return format!("{sign}0.0"); }
    let (d, e) = get();
    let d = std::str::from_utf8(&d).unwrap_or("0");
    if !(-3..7).contains(&e) {
        let rest = if d.len() > 1 { &d[1..] } else { "0" };
        return format!("{sign}{}.{rest}E{e}", &d[..1]);
    }
    if e < 0 { return format!("{sign}0.{}{d}", "0".repeat(-e as usize - 1)); }
    let int = e as usize + 1;
    if d.len() <= int { format!("{sign}{d}{}.0", "0".repeat(int - d.len())) } else { format!("{sign}{}.{}", &d[..int], &d[int..]) }
}
fn show64(d: f64) -> String { java_float(d, || digits64(d.abs())) }
fn show32(d: f32) -> String { java_float(d as f64, || digits32(d.abs())) }

/// `%.nf`: rounds the shortest digits half up, like java.util.Formatter.
fn fixed(x: f64, prec: usize) -> String {
    let (mut d, mut e) = if x == 0.0 { (vec![b'0'], 0) } else { digits64(x.abs()) };
    let keep = e + 1 + prec as i32;
    if keep < d.len() as i32 {
        let up = keep >= 0 && d[keep as usize] >= b'5';
        d.truncate(keep.max(0) as usize);
        if up {
            while d.last() == Some(&b'9') { d.pop(); }
            match d.last_mut() {
                Some(c) => *c += 1,
                None => { d.push(b'1'); e += 1; }
            }
        }
    }
    let digit = |i: i32| if i >= 0 { d.get(i as usize).map_or('0', |&c| c as char) } else { '0' };
    let mut s = String::from(if x.is_sign_negative() { "-" } else { "" });
    if e < 0 { s.push('0'); }
    s.extend((0..=e).map(digit));
    if prec > 0 { s.push('.'); }
    s.extend((1..=prec as i32).map(|i| digit(e + i)));
    s
}

fn parse_double(s: &str) -> Option<f64> {
    let t = s.trim();
    let (sign, bare) = match t.as_bytes().first()? { b'-' => (-1.0, &t[1..]), b'+' => (1.0, &t[1..]), _ => (1.0, t) };
    match bare { "NaN" => return Some(f64::NAN), "Infinity" => return Some(sign * f64::INFINITY), _ => {} }
    let bare = bare.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(bare);
    if !bare.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) || bare.starts_with(['+', '-']) { return None; }
    bare.parse::<f64>().ok().map(|d| sign * d)
}

// ---- String concatenation (invokedynamic makeConcatWithConstants)

/// Payload of CONCAT. In the recipe, \u{1} is an argument and \u{2} a constant.
#[repr(C)]
pub struct Concat { pub recipe: *const c_char, pub desc: *const c_char, pub consts: *mut *mut Obj }

pub unsafe fn concat(r: *mut Val, pc: *mut Ins) {
    let out = &mut (*context()).buffer;
    out.clear();
    let x = &*((*pc).u as *const Concat);
    let mut regs = pc.add(1) as *const u16;
    let (mut desc, mut consts) = (&bytes(x.desc)[1..], x.consts);
    let ascii = |out: &mut Vec<u16>, s: &str| out.extend(s.bytes().map(u16::from));
    let recipe = bytes(x.recipe);
    let mut i = 0;
    while i < recipe.len() {
        let c = recipe[i] as u16;
        i += 1;
        match c {
            1 => {
                let (t, rest) = desc_type(desc);
                desc = rest;
                let v = *r.add(*regs as usize);
                regs = regs.add(if matches!(t, b'J' | b'D') { 2 } else { 1 });
                match t {
                    b'A' if v.a.is_null() => ascii(out, "null"),
                    b'A' => out.extend_from_slice(chars(v.a)),
                    b'Z' => ascii(out, if v.i != 0 { "true" } else { "false" }),
                    b'C' => out.push(v.i as u16),
                    b'F' => ascii(out, &show32(v.f)),
                    b'D' => ascii(out, &show64(v.d)),
                    _ => push_int(out, if t == b'J' { v.j } else { v.i as i64 }),
                }
            }
            2 => { out.extend_from_slice(chars(*consts)); consts = consts.add(1); }
            _ if c < 0x80 => out.push(c),
            _ => {
                let low = |k: usize| recipe.get(k).map_or(0, |&b| b as u16 & 63);
                if c < 0xE0 { out.push((c & 31) << 6 | low(i)); i += 1; } else { out.push((c & 15) << 12 | low(i) << 6 | low(i + 1)); i += 2; }
            }
        }
    }
    (*r.add((*pc).a as usize)).a = string16(out);
}
fn push_int(out: &mut Vec<u16>, v: i64) {
    let (mut buf, mut n, mut u) = ([0u16; 20], 20, v.unsigned_abs());
    loop { n -= 1; buf[n] = b'0' as u16 + (u % 10) as u16; u /= 10; if u == 0 { break; } }
    if v < 0 { out.push(b'-' as u16); }
    out.extend_from_slice(&buf[n..]);
}

// ---- Helpers for native methods

/// Argument slots of a native call.
struct Args(*mut Val);
impl Args {
    unsafe fn i(&self, n: usize) -> i32 { (*self.0.add(n)).i }
    unsafe fn j(&self, n: usize) -> i64 { (*self.0.add(n)).j }
    unsafe fn d(&self, n: usize) -> f64 { (*self.0.add(n)).d }
    unsafe fn f(&self, n: usize) -> f32 { (*self.0.add(n)).f }
    unsafe fn a(&self, n: usize) -> *mut Obj { (*self.0.add(n)).a }
    unsafe fn str(&self, n: usize) -> String { to_rust(self.a(n)) }
    /// Memory named by the first two arguments of the natives of `Cells`: object and offset, or minus an address.
    unsafe fn cell<T>(&self) -> *mut T {
        let at = self.j(1);
        if at < 0 { -at as usize as *mut T } else { Obj::field(self.a(0), at as u32) }
    }
}
unsafe fn throw_null() -> Val { throw("java/lang/NullPointerException", None); Val::ZERO }
unsafe fn out_of_memory() -> Val { throw("java/lang/OutOfMemoryError", Some("Java heap space")); Val::ZERO }
unsafe fn class_of(a: &Args) -> *mut Class { *Obj::field::<i64>(a.a(0), vm.ocptr) as *mut Class }
fn dotted(s: &str) -> String { s.replace('/', ".") }
pub unsafe fn string_array(v: &[String]) -> *mut Obj {
    let r = newarr(arrayof(vm.string), v.len() as i32);
    for (slot, s) in Obj::slice::<*mut Obj>(r).iter_mut().zip(v) { *slot = string(s); }
    r
}

// ---- Threads

unsafe fn thread_of(o: *mut Obj) -> Option<*mut Thread> { threads().find(|&t| (*t).obj == o && (*t).state != T_DEAD) }
unsafe fn notify(o: *mut Obj, all: bool) -> Val {
    if Obj::owner(o) != (*vm.cur).id { throw("java/lang/IllegalMonitorStateException", Some("current thread is not owner")); return Val::ZERO; }
    for t in threads().filter(|&t| (*t).state == T_WAITING && (*t).wobj == o).take(if all { usize::MAX } else { 1 }) { (*t).state = T_RELOCK; }
    crate::thread::mark_contended(o); // so that unlocking wakes carriers up
    Val::ZERO
}
/// Consumes the interrupt flag; true if an InterruptedException is now pending.
unsafe fn interrupted() -> bool {
    if (*vm.cur).intr == 0 { return false; }
    (*vm.cur).intr = 0;
    throw("java/lang/InterruptedException", None);
    true
}

// ---- Stack traces: a long[] of (method, bytecode offset) pairs

pub unsafe fn fill_trace(ex: *mut Obj) {
    let mut frames: Vec<i64> = vec![];
    let mut constructing = true;
    let mut r = vm.r;
    while !r.is_null() && frames.len() < 2048 {
        let m = frame_method(r);
        if !(*m).bpc.is_null() {
            // Skip the constructors of the exception itself.
            constructing = constructing && ((*m).cls == vm.throwable || (bytes((*m).name) == b"<init>" && is_a((*m).cls, vm.throwable)));
            if !constructing {
                let at = frame_pc(r).offset_from((*m).ins) as usize;
                frames.extend([m as i64, *(*m).bpc.add(at) as i64]);
            }
        }
        r = frame_prev(r);
    }
    let t = newarr(load_class(b"[J"), frames.len() as i32);
    if t.is_null() { return; }
    Obj::slice::<i64>(t).copy_from_slice(&frames);
    *Obj::field(ex, vm.otrace) = t;
}
unsafe fn line_of(m: *mut Method, pc: u16) -> u16 {
    if (*m).nlines == 0 { return 0; }
    let rows = std::slice::from_raw_parts((*m).lines, (*m).nlines as usize * 4);
    let rows = rows.as_chunks::<4>().0.iter().map(|c| (u16::from_be_bytes([c[0], c[1]]), u16::from_be_bytes([c[2], c[3]])));
    rows.filter(|(start, _)| *start <= pc).max_by_key(|(start, _)| *start).map_or(0, |(_, line)| line)
}

// ---- Records

unsafe fn instance_fields(k: *mut Class) -> impl Iterator<Item = &'static mut Field> { Class::fields(k).iter_mut().filter(|f| f.flags & ACC_STATIC == 0) }
/// Field value as an object, boxing primitives.
unsafe fn boxed_field(o: *mut Obj, f: &Field) -> *mut Obj {
    let t = bytes(f.desc)[0];
    let class = match t {
        b'Z' => "Boolean", b'B' => "Byte", b'C' => "Character", b'S' => "Short", b'I' => "Integer", b'J' => "Long", b'F' => "Float", b'D' => "Double",
        _ => return *Obj::field(o, f.off),
    };
    let k = load_class(format!("java/lang/{class}").as_bytes());
    let b = alloc(k, (*k).isize);
    let off = (*find_field(k, "value")).off;
    std::ptr::copy_nonoverlapping(Obj::field::<u8>(o, f.off), Obj::field::<u8>(b, off), type_size(t) as usize);
    b
}

/// Random bits from the operating system.
fn random() -> i64 {
    #[cfg(unix)]
    {
        let mut b = [0; 8];
        if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b)).is_ok() { return i64::from_ne_bytes(b); }
    }
    // The standard library seeds this from the page's crypto.getRandomValues.
    std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), now_ns()) as i64
}
/// Case mapping, for characters that map to a single one.
fn one_char(c: i32, f: impl Fn(char) -> String) -> i32 {
    let Some(from) = char::from_u32(c as u32) else { return c };
    let to = f(from);
    let mut it = to.chars();
    match (it.next(), it.next()) { (Some(x), None) => x as i32, _ => c }
}
fn primitive_name(t: u8) -> &'static str {
    match t { b'Z' => "boolean", b'V' => "void", t => ["byte", "char", "short", "int", "long", "float", "double"][type_index(t)] }
}
unsafe fn byte_array(b: Option<&[u8]>) -> Val {
    let Some(b) = b else { return Val::ZERO };
    let o = newarr(load_class(b"[B"), b.len() as c_int);
    if !o.is_null() { Obj::slice::<u8>(o).copy_from_slice(b); }
    Val::obj(o)
}
/// Bounds of a string or array copy, as `offset..offset + n` within `len`.
fn in_bounds(off: i32, n: i32, len: u32) -> bool { off >= 0 && n >= 0 && off as i64 + n as i64 <= len as i64 }

/// Offset of the only field of an object, of this size.
const fn after_header(size: usize) -> u32 { HDR.next_multiple_of(size as u32) }

/// Natives that read or change what threads share, other than objects: they run with the VM lock held.
/// The others take it themselves for the part that needs it.
pub fn needs_lock(class: &[u8], name: &[u8]) -> bool {
    match class {
        b"java/lang/Object" => matches!(name, b"notify" | b"notifyAll" | b"wait0"),
        b"java/lang/Thread" => !matches!(name, b"currentThread" | b"yield" | b"holdsLock" | b"interrupted" | b"processors0"),
        b"java/lang/System" => name == b"exit",
        b"java/lang/Class" => matches!(name, b"res0" | b"bytes0"),
        b"java/io/PrintStream" | b"java/io/FileIO" | b"java/lang/ClassLoader" => true,
        _ => false,
    }
}

/// Declares the table of natives. Each body sees its arguments as `a`.
macro_rules! natives {
    ($($class:literal { $($name:literal => |$a:ident| $body:expr),* $(,)? })*) => {
        pub fn find(class: &[u8], name: &[u8]) -> Option<Native> {
            $($(
                if class == $class.as_bytes() && name == $name.as_bytes() {
                    unsafe extern "C" fn f(args: *mut Val) -> Val { let $a = Args(args); let _ = &$a; $body }
                    return Some(f);
                }
            )*)*
            None
        }
    };
}

natives! {
    "java/lang/Object" {
        "getClass" => |a| Val::obj(mirror((*a.a(0)).cls)),
        "hashCode" => |a| Val::int((((a.a(0) as u64) >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 34) as i32),
        "clone" => |a| {
            let o = a.a(0);
            let k = (*o).cls;
            let size = if (*k).elem.is_null() { (*k).isize } else { DATA as u32 + ((*o).len << (*k).eshift) };
            let c = alloc(k, size);
            if c.is_null() { return out_of_memory(); }
            std::ptr::copy_nonoverlapping(Obj::field::<u8>(o, HDR), Obj::field::<u8>(c, HDR), (size - HDR) as usize);
            Val::obj(c)
        },
        "notify" => |a| notify(a.a(0), false),
        "notifyAll" => |a| notify(a.a(0), true),
        "wait0" => |a| {
            let (o, t) = (a.a(0), &mut *vm.cur);
            if Obj::owner(o) != t.id { throw("java/lang/IllegalMonitorStateException", Some("current thread is not owner")); return Val::ZERO; }
            if interrupted() { return Val::ZERO; }
            // Thread.join: the thread may have ended since the caller looked, and will not notify any more.
            if is_a((*o).cls, vm.thread) && thread_of(o).is_none() { return Val::ZERO; }
            // Release the lock whatever its depth; the scheduler restores it on wake-up.
            t.cnt = release_all(o);
            t.state = T_WAITING;
            t.wobj = o;
            t.wake = if a.j(1) != 0 { wake_after(a.j(1)) } else { 0 };
            vm.resched = 1;
            Val::ZERO
        },
    }
    "java/lang/Thread" {
        "start0" => |a| { let t = spawn(a.a(0)); if !t.is_null() { (*t).daemon = a.i(1) as u8; cores::thread_started(); } Val::ZERO },
        "currentThread" => |a| Val::obj((*vm.cur).obj),
        "isAlive" => |a| Val::bool(thread_of(a.a(0)).is_some()),
        "sleep0" => |a| {
            if interrupted() { return Val::ZERO; }
            (*vm.cur).state = T_SLEEP;
            (*vm.cur).wake = wake_after(a.j(0));
            vm.resched = 1;
            Val::ZERO
        },
        "processors0" => |a| Val::int(cores::count() as i32),
        "yield" => |a| { vm.resched = 1; Val::ZERO },
        "holdsLock" => |a| Val::bool(Obj::owner(a.a(0)) == (*vm.cur).id),
        "isInterrupted" => |a| Val::bool(thread_of(a.a(0)).is_some_and(|t| (*t).intr != 0)),
        "interrupted" => |a| Val::bool(std::mem::take(&mut (*vm.cur).intr) != 0),
        "interrupt" => |a| {
            let Some(t) = thread_of(a.a(0)) else { return Val::ZERO };
            let t = &mut *t;
            if !matches!(t.state, T_SLEEP | T_WAITING) { t.intr = 1; return Val::ZERO; }
            t.state = if t.state == T_SLEEP { T_RUN } else { T_RELOCK };
            t.wake = 0;
            cores::wake();
            let pending = vm.exc;
            throw("java/lang/InterruptedException", if t.wobj.is_null() { Some("sleep interrupted") } else { None });
            t.exc = std::mem::replace(&mut vm.exc, pending); // delivered when the thread runs again
            Val::ZERO
        },
        // Index in Thread.State
        "state0" => |a| Val::int(match thread_of(a.a(0)) {
            None => 5,
            Some(t) => match (*t).state { T_RUN => 1, T_BLOCKED | T_RELOCK => 2, _ => if (*t).wake != 0 { 4 } else { 3 } },
        }),
    }
    "java/lang/System" {
        "cwd0" => |_a| Val::obj(string(&std::env::current_dir().map_or("/".into(), |d| d.to_string_lossy().into_owned()))),
        "arraycopy" => |a| {
            let (s, sp, d, dp, n) = (a.a(0), a.i(1), a.a(2), a.i(3), a.i(4));
            if s.is_null() || d.is_null() { return throw_null(); }
            let (sk, dk) = (&*(*s).cls, &*(*d).cls);
            if sk.elem.is_null() || dk.elem.is_null() || sk.etype != dk.etype { throw("java/lang/ArrayStoreException", None); return Val::ZERO; }
            if !in_bounds(sp, n, (*s).len) || !in_bounds(dp, n, (*d).len) {
                throw("java/lang/ArrayIndexOutOfBoundsException", Some(&format!("arraycopy: length {n} out of bounds")));
                return Val::ZERO;
            }
            if sk.etype == 0 && !is_a((*s).cls, (*d).cls) {
                for i in 0..n as usize {
                    let o = Obj::slice::<*mut Obj>(s)[sp as usize + i];
                    if !o.is_null() && !is_a((*o).cls, dk.elem) { throw("java/lang/ArrayStoreException", None); return Val::ZERO; }
                    publish();
                    Obj::slice::<*mut Obj>(d)[dp as usize + i] = o;
                }
                return Val::ZERO;
            }
            let h = sk.eshift;
            if sk.etype == 0 { publish(); }
            std::ptr::copy(Obj::data::<u8>(s).add((sp as usize) << h), Obj::data::<u8>(d).add((dp as usize) << h), (n as usize) << h);
            Val::ZERO
        },
        "nanoTime" => |a| Val::long(now_ns()),
        "currentTimeMillis" => |a| Val::long(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as i64),
        "exit" => |a| { flush(); std::process::exit(a.i(0)) },
        "gc" => |a| { crate::heap::demand(); Val::ZERO },
        "identityHashCode0" => |a| Val::int((((a.a(0) as u64) >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 34) as i32),
        "gcCount" => |a| Val::int(crate::heap::collections() as i32),
    }
    "java/io/PrintStream" {
        "write0" => |a| {
            let c = chars(a.a(1));
            // Short ASCII text, the common case, is written without a heap allocation.
            let mut buf = [0u8; 256];
            if c.len() <= buf.len() && c.iter().all(|&x| x < 128) {
                for (b, &x) in buf.iter_mut().zip(c) { *b = x as u8; }
                write_out(a.i(0), &buf[..c.len()]);
            } else {
                write_out(a.i(0), a.str(1).as_bytes());
            }
            Val::ZERO
        },
        "flush0" => |a| { flush(); Val::ZERO },
    }
    "java/io/FileIO" {
        "open" => |a| Val::int(io::open(&a.str(0), a.i(1))),
        "close" => |a| { if a.i(0) > 2 { io::close(a.i(0)); } Val::ZERO },
        "read" => |a| {
            let (fd, b, off, n) = (a.i(0), a.a(1), a.i(2), a.i(3));
            if fd == 0 { flush(); }
            if !in_bounds(off, n, (*b).len) { return Val::int(-1); }
            let r = blocking(|| io::read(fd, &mut Obj::slice::<u8>(b)[off as usize..(off + n) as usize]));
            Val::int(if r == 0 { -1 } else { r })
        },
        "write" => |a| {
            let (fd, b, off, n) = (a.i(0), a.a(1), a.i(2), a.i(3));
            if !in_bounds(off, n, (*b).len) { return Val::int(-1); }
            let data = &Obj::slice::<u8>(b)[off as usize..(off + n) as usize];
            if fd <= 2 { write_out(fd, data); return Val::int(n); }
            Val::int(blocking(|| io::write(fd, data)))
        },
        "stat" => |a| Val::long(match std::fs::metadata(a.str(0)) {
            Err(_) => -1,
            Ok(m) => match a.i(1) {
                0 => m.len() as i64,
                1 => m.is_dir() as i64,
                3 => std::fs::symlink_metadata(a.str(0)).is_ok_and(|m| m.is_symlink()) as i64,
                _ => m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64 * 1000),
            },
        }),
        "delete" => |a| { let p = a.str(0); Val::bool(std::fs::remove_file(&p).or_else(|_| std::fs::remove_dir(&p)).is_ok()) },
        "mkdir" => |a| Val::bool(std::fs::create_dir(a.str(0)).is_ok()),
        "rename" => |a| Val::bool(std::fs::rename(a.str(0), a.str(1)).is_ok()),
        "list" => |a| match std::fs::read_dir(a.str(0)) {
            Err(_) => Val::ZERO,
            Ok(d) => Val::obj(string_array(&d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>())),
        },
        "listen" => |a| Val::int(io::listen(if a.i(1) != 0 { "127.0.0.1" } else { "0.0.0.0" }, a.i(0) as u16)),
        "accept" => |a| Val::int(blocking(|| io::accept(a.i(0)))),
        "port" => |a| Val::int(io::port(a.i(0))),
        "connect" => |a| { let host = a.str(0); Val::int(blocking(|| io::connect(&host, a.i(1) as u16))) },
    }
    "java/lang/String" {
        "intern" => |a| Val::obj(intern(a.a(0))),
        "equals" => |a| {
            let (x, y) = (a.a(0), a.a(1));
            Val::bool(x == y || (!y.is_null() && (*y).cls == vm.string && chars(x) == chars(y)))
        },
    }
    "java/util/concurrent/atomic/AtomicInteger" {
        "getAndAdd" => |a| Val::int(AtomicI32::from_ptr(Obj::field(a.a(0), HDR)).fetch_add(a.i(1), SeqCst)),
        "getAndSet" => |a| Val::int(AtomicI32::from_ptr(Obj::field(a.a(0), HDR)).swap(a.i(1), SeqCst)),
        "compareAndSet" => |a| Val::bool(AtomicI32::from_ptr(Obj::field(a.a(0), HDR)).compare_exchange(a.i(1), a.i(2), SeqCst, SeqCst).is_ok()),
    }
    "java/util/concurrent/atomic/AtomicLong" {
        "getAndAdd" => |a| Val::long(AtomicI64::from_ptr(Obj::field(a.a(0), after_header(8))).fetch_add(a.j(1), SeqCst)),
        "getAndSet" => |a| Val::long(AtomicI64::from_ptr(Obj::field(a.a(0), after_header(8))).swap(a.j(1), SeqCst)),
        "compareAndSet" => |a| Val::bool(AtomicI64::from_ptr(Obj::field(a.a(0), after_header(8))).compare_exchange(a.j(1), a.j(3), SeqCst, SeqCst).is_ok()),
    }
    "java/util/concurrent/atomic/AtomicBoolean" {
        "compareAndSet" => |a| Val::bool(AtomicI8::from_ptr(Obj::field(a.a(0), HDR)).compare_exchange(a.i(1) as i8, a.i(2) as i8, SeqCst, SeqCst).is_ok()),
    }
    "java/util/concurrent/atomic/AtomicReference" {
        "getAndSet" => |a| Val::obj(AtomicPtr::from_ptr(Obj::field(a.a(0), after_header(size_of::<*mut Obj>()))).swap(a.a(1), SeqCst)),
        "compareAndSet" => |a| Val::bool(AtomicPtr::from_ptr(Obj::field(a.a(0), after_header(size_of::<*mut Obj>()))).compare_exchange(a.a(1), a.a(2), SeqCst, SeqCst).is_ok()),
    }
    "java/util/concurrent/atomic/Cells" {
        "elements0" => |_a| Val::long(DATA as i64),
        "reference0" => |_a| Val::int(size_of::<*mut Obj>() as i32),
        "offset0" => |a| {
            let f = find_field(class_of(&a), &a.str(1));
            Val::long(if (*f).flags & ACC_STATIC != 0 { -(&raw const (*f).sv as i64) } else { (*f).off as i64 })
        },
        "get" => |a| Val::long(match a.i(3) {
            1 => AtomicI8::from_ptr(a.cell()).load(SeqCst) as i64,
            2 => AtomicI16::from_ptr(a.cell()).load(SeqCst) as i64,
            4 => AtomicI32::from_ptr(a.cell()).load(SeqCst) as i64,
            _ => AtomicI64::from_ptr(a.cell()).load(SeqCst),
        }),
        "put" => |a| {
            let v = a.j(4);
            match a.i(3) {
                1 => AtomicI8::from_ptr(a.cell()).store(v as i8, SeqCst),
                2 => AtomicI16::from_ptr(a.cell()).store(v as i16, SeqCst),
                4 => AtomicI32::from_ptr(a.cell()).store(v as i32, SeqCst),
                _ => AtomicI64::from_ptr(a.cell()).store(v, SeqCst),
            }
            Val::ZERO
        },
        "cas" => |a| {
            let (from, to) = (a.j(4), a.j(6));
            Val::bool(match a.i(3) {
                1 => AtomicI8::from_ptr(a.cell()).compare_exchange(from as i8, to as i8, SeqCst, SeqCst).is_ok(),
                2 => AtomicI16::from_ptr(a.cell()).compare_exchange(from as i16, to as i16, SeqCst, SeqCst).is_ok(),
                4 => AtomicI32::from_ptr(a.cell()).compare_exchange(from as i32, to as i32, SeqCst, SeqCst).is_ok(),
                _ => AtomicI64::from_ptr(a.cell()).compare_exchange(from, to, SeqCst, SeqCst).is_ok(),
            })
        },
        "getObject" => |a| Val::obj(AtomicPtr::from_ptr(a.cell()).load(SeqCst)),
        "putObject" => |a| { AtomicPtr::from_ptr(a.cell()).store(a.a(3), SeqCst); Val::ZERO },
        "casObject" => |a| Val::bool(AtomicPtr::from_ptr(a.cell()).compare_exchange(a.a(3), a.a(4), SeqCst, SeqCst).is_ok()),
        "swapObject" => |a| Val::obj(AtomicPtr::from_ptr(a.cell()).swap(a.a(3), SeqCst)),
        "fence" => |_a| { fence(SeqCst); Val::ZERO },
    }
    "java/util/zip/Inflater" {
        "inflate0" => |a| {
            let input = &Obj::slice::<u8>(a.a(0))[a.i(1) as usize..(a.i(1) + a.i(2)) as usize];
            match crate::zip::inflate(input, a.i(3) != 0) { Some((out, used)) => { (*vm.cur).inflated = used as i32; byte_array(Some(&out)) } None => Val::ZERO }
        },
        "used0" => |a| Val::int((*vm.cur).inflated),
    }
    "java/util/zip/GZIPOutputStream" { "deflate0" => |a| byte_array(Some(&miniz_oxide::deflate::compress_to_vec(Obj::slice::<u8>(a.a(0)), a.i(1) as u8))) }
    "java/security/SecureRandom" { "next0" => |a| Val::long(random()) }
    "java/lang/Integer" { "toString" => |a| { let mut v = vec![]; push_int(&mut v, a.i(0) as i64); Val::obj(string16(&v)) } }
    "java/lang/Long" { "toString" => |a| { let mut v = vec![]; push_int(&mut v, a.j(0)); Val::obj(string16(&v)) } }
    "java/lang/Float" {
        "toString" => |a| Val::obj(string(&show32(a.f(0)))),
        "floatToIntBits" => |a| Val::int(if a.f(0).is_nan() { 0x7fc0_0000 } else { a.i(0) }),
        "floatToRawIntBits" => |a| Val::int(a.i(0)),
        "intBitsToFloat" => |a| Val::float(a.f(0)),
    }
    "java/lang/Double" {
        "toString" => |a| Val::obj(string(&show64(a.d(0)))),
        "fixed" => |a| Val::obj(string(&fixed(a.d(0), a.i(2).clamp(0, 340) as usize))),
        "parseDouble" => |a| {
            if a.a(0).is_null() { return throw_null(); }
            let s = a.str(0);
            if let Some(d) = parse_double(&s) { return Val::double(d); }
            let m = if s.trim().is_empty() { "empty String".into() } else { format!("For input string: \"{s}\"") };
            throw("java/lang/NumberFormatException", Some(&m));
            Val::ZERO
        },
        "doubleToRawLongBits" => |a| Val::long(a.j(0)),
        "longBitsToDouble" => |a| Val::long(a.j(0)),
        "doubleToLongBits" => |a| Val::long(if a.d(0).is_nan() { 0x7ff8 << 48 } else { a.j(0) }),
    }
    "java/lang/StringBuilder" {
        // Writes a number into the buffer and returns its length.
        "putd" => |a| {
            let s = if a.i(4) != 0 { show32(a.d(2) as f32) } else { show64(a.d(2)) };
            let free = Obj::slice::<u16>(a.a(0)).get_mut(a.i(1) as usize..).unwrap_or_default();
            for (slot, c) in free.iter_mut().zip(s.bytes()) { *slot = c as u16; }
            Val::int(s.len() as i32)
        },
    }
    "java/lang/Math" {
        "sin" => |a| Val::double(a.d(0).sin()), "cos" => |a| Val::double(a.d(0).cos()), "tan" => |a| Val::double(a.d(0).tan()),
        "asin" => |a| Val::double(a.d(0).asin()), "acos" => |a| Val::double(a.d(0).acos()), "atan" => |a| Val::double(a.d(0).atan()),
        "sinh" => |a| Val::double(a.d(0).sinh()), "cosh" => |a| Val::double(a.d(0).cosh()), "tanh" => |a| Val::double(a.d(0).tanh()),
        "exp" => |a| Val::double(a.d(0).exp()), "expm1" => |a| Val::double(a.d(0).exp_m1()),
        "log" => |a| Val::double(a.d(0).ln()), "log10" => |a| Val::double(a.d(0).log10()), "log1p" => |a| Val::double(a.d(0).ln_1p()),
        "sqrt" => |a| Val::double(a.d(0).sqrt()), "floor" => |a| Val::double(a.d(0).floor()), "ceil" => |a| Val::double(a.d(0).ceil()),
        "rint" => |a| Val::double(a.d(0).round_ties_even()),
        "cbrt" => |a| {
            // The C library is off by one unit now and then: one Newton step with exact products.
            let x = a.d(0);
            let r = x.cbrt();
            if r == 0.0 || !r.is_finite() { return Val::double(r); }
            let sq = r * r;
            let error = sq.mul_add(r, -x) + r * r.mul_add(r, -sq);
            Val::double(r - error / (3.0 * sq))
        },
        "pow" => |a| {
            let (x, y) = (a.d(0), a.d(2));
            Val::double(if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) { f64::NAN } else if y == 2.0 { x * x } else { x.powf(y) })
        },
        "atan2" => |a| Val::double(a.d(0).atan2(a.d(2))),
        "hypot" => |a| Val::double(a.d(0).hypot(a.d(2))),
    }
    "java/lang/ClassLoader" { "addPath0" => |a| { #[cfg(not(target_family = "wasm"))] crate::zip::add_path(&a.str(0)); #[cfg(target_family = "wasm")] let _ = a; Val::ZERO } }
    "java/lang/Class" {
        "getName" => |a| {
            let k = &*class_of(&a);
            Val::obj(string(&if k.elem.is_null() && k.etype != 0 { primitive_name(k.etype).into() } else { dotted(&text(k.name)) }))
        },
        "getSimpleName" => |a| {
            let (mut k, mut dims) = (class_of(&a), 0);
            while !(*k).elem.is_null() { k = (*k).elem; dims += 1; }
            let full = text((*k).name);
            let name = match (*k).etype {
                0 => {
                    let base = full.rsplit('/').next().unwrap_or(&full);
                    match (base.find("$$Lambda"), base.rfind('$')) {
                        (None, Some(i)) if i + 1 < base.len() => base[i + 1..].trim_start_matches(|c: char| c.is_ascii_digit()),
                        _ => base,
                    }.to_string()
                }
                t => primitive_name(t).into(),
            };
            Val::obj(string(&(name + &"[]".repeat(dims))))
        },
        "isInstance" => |a| Val::bool(!a.a(1).is_null() && is_a((*a.a(1)).cls, class_of(&a))),
        "getSuperclass" => |a| { let s = (*class_of(&a)).sup; Val::obj(if s.is_null() { null_mut() } else { mirror(s) }) },
        "isInterface" => |a| Val::bool((*class_of(&a)).flags & ACC_INTERFACE != 0),
        "isArray" => |a| Val::bool(!(*class_of(&a)).elem.is_null()),
        "getComponentType" => |a| { let e = (*class_of(&a)).elem; Val::obj(if e.is_null() { null_mut() } else { mirror(e) }) },
        "values0" => |a| { let f = find_field(class_of(&a), "$VALUES"); if f.is_null() { Val::ZERO } else { (*f).sv } },
        "newArray" => |a| Val::obj(newarr(arrayof(class_of(&a)), a.i(1))),
        "res0" => |a| byte_array(crate::zip::find(a.str(0).as_bytes(), false)),
        // What java.lang.reflect is built on: the rest is Java, including the bytecode it generates for calls.
        "bytes0" => |a| byte_array(crate::class::class_bytes(class_of(&a))),
        "load0" => |a| { let k = load_class(a.str(0).as_bytes()); Val::obj(if k.is_null() { null_mut() } else { mirror(k) }) },
        "primitive0" => |a| Val::obj(mirror(primitive(a.i(0) as u8))),
        "flags0" => |a| Val::int((*class_of(&a)).flags as i32),
        "primitive1" => |a| { let k = &*class_of(&a); Val::int(if k.elem.is_null() { k.etype as i32 } else { 0 }) },
        "initialized0" => |a| Val::bool((*class_of(&a)).state == C_DONE),
        "interfaces0" => |a| {
            let k = &*class_of(&a);
            let o = newarr(arrayof(vm.class_c), k.nifs);
            if !o.is_null() { for (to, &i) in Obj::slice::<*mut Obj>(o).iter_mut().zip(slice(k.ifs, k.nifs).iter()) { *to = mirror(i); } }
            Val::obj(o)
        },
        "define0" => |a| { let k = define(Obj::slice::<u8>(a.a(0))); Val::obj(if k.is_null() { null_mut() } else { mirror(k) }) },
        "allocate0" => |a| { let k = class_of(&a); Val::obj(alloc(k, (*k).isize)) },
    }
    "java/lang/Character" {
        // 1: letter, 2: upper case, 4: lower case, 8: digit or number, 16: white space
        "props" => |a| Val::int(char::from_u32(a.i(0) as u32).map_or(0, |c| {
            c.is_alphabetic() as i32 | (c.is_uppercase() as i32) << 1 | (c.is_lowercase() as i32) << 2 | (c.is_numeric() as i32) << 3 | (c.is_whitespace() as i32) << 4
        })),
        "upper" => |a| Val::int(one_char(a.i(0), |c| c.to_uppercase().collect())),
        "lower" => |a| Val::int(one_char(a.i(0), |c| c.to_lowercase().collect())),
    }
    "java/lang/Throwable" {
        "fillInStackTrace" => |a| { fill_trace(a.a(0)); Val::obj(a.a(0)) },
        "trace0" => |a| {
            let t = *Obj::field::<*mut Obj>(a.a(0), vm.otrace);
            let mut s = String::new();
            if t.is_null() { return Val::obj(string(&s)); }
            for f in Obj::slice::<i64>(t).as_chunks::<2>().0 {
                let m = f[0] as *mut Method;
                let k = &*(*m).cls;
                let class = dotted(&text(k.name));
                if class.contains("$$Lambda") { continue; }
                s += &format!("\tat {class}.{}", text((*m).name));
                s += &match line_of(m, f[1] as u16) {
                    0 => "(mjvm)\n".to_string(),
                    n => format!("({}:{n})\n", if k.src.is_null() { "?".into() } else { text(k.src) }),
                };
            }
            Val::obj(string(&s))
        },
    }
    "java/lang/Record" {
        "vals" => |a| {
            let o = a.a(0);
            let v: Vec<_> = instance_fields((*o).cls).map(|f| boxed_field(o, f)).collect();
            let r = newarr(arrayof(vm.object), v.len() as i32);
            Obj::slice::<*mut Obj>(r).copy_from_slice(&v);
            Val::obj(r)
        },
        "names" => |a| Val::obj(string_array(&instance_fields((*a.a(0)).cls).map(|f| text(f.name).into_owned()).collect::<Vec<_>>())),
    }
}
