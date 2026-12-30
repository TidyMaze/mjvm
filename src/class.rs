//! Class loading and linking, symbols and strings.

use crate::cores::{hold, multi, publish};
use crate::heap::{alloc, newarr};
use crate::native;
use crate::vm::*;
use crate::zip;
use std::collections::HashMap;
use std::ffi::{c_char, c_int};
use std::ptr::{null, null_mut};

#[derive(Default)]
struct Tables {
    /// Bytes of the classes made by the program, for reflection.
    defined: HashMap<*const c_char, &'static [u8]>,
    symbols: HashMap<&'static [u8], *const c_char>,
    classes: HashMap<*const c_char, *mut Class>,
    order: Vec<*mut Class>,
    strings: HashMap<Vec<u16>, *mut Obj>,
    prims: HashMap<u8, *mut Class>,
    /// (receiver class, interface method) -> implementation
    itable: HashMap<(*mut Class, *mut Method), *mut Method>,
}
static TABLES: Global<Option<Tables>> = Global::new(None);
fn tables() -> &'static mut Tables { unsafe { TABLES.get().get_or_insert_with(Tables::default) } }

/// Moves a vector to memory that is never freed, for C-layout structs.
fn leak<T>(v: Vec<T>) -> *mut T { if v.is_empty() { null_mut() } else { Box::leak(v.into_boxed_slice()).as_mut_ptr() } }
fn zeroed<T>() -> T { unsafe { std::mem::zeroed() } } // only used for C structs, where all-zero is valid

// ---- Symbols: one pointer per distinct name, so names compare by address.

pub fn symbol(s: &[u8]) -> *const c_char {
    let _held = unsafe { hold() };
    let t = tables();
    if let Some(&p) = t.symbols.get(s) { return p; }
    let mut v = s.to_vec();
    v.push(0);
    let v: &'static [u8] = Box::leak(v.into_boxed_slice());
    t.symbols.insert(&v[..s.len()], v.as_ptr() as *const c_char);
    v.as_ptr() as *const c_char
}

/// Calls `f` on every object kept alive by classes and interned strings.
pub unsafe fn for_each_root(mut f: impl FnMut(*mut Obj)) {
    let t = tables();
    for &s in t.strings.values() { f(s); }
    for &k in &t.order {
        f((*k).mirror);
        for x in Class::fields(k) {
            if x.flags & ACC_STATIC != 0 && type_index(bytes(x.desc)[0]) == 7 { f(x.sv.a); }
        }
    }
}

// ---- Lookup

unsafe fn register(k: *mut Class) {
    tables().classes.insert((*k).name, k);
    tables().order.push(k);
}

unsafe fn set_super(k: *mut Class, s: *mut Class) {
    let k = &mut *k;
    k.sup = s;
    if !s.is_null() {
        k.supers = (*s).supers;
        k.depth = (*s).depth + 1;
    }
    if k.depth < 8 { k.supers[k.depth as usize] = k; }
}

pub unsafe fn arrayof(e: *mut Class) -> *mut Class {
    if !(*e).arr.is_null() { return (*e).arr; }
    let _held = hold();
    if !(*e).arr.is_null() { return (*e).arr; }
    let name = bytes((*e).name);
    let full = if !(*e).elem.is_null() || (*e).etype != 0 { [b"[", name].concat() } else { [b"[L", name, b";"].concat() };
    let k = Box::leak(Box::new(Class { name: symbol(&full), elem: e, kind: 2, eshift: size_of::<usize>().trailing_zeros() as u8, state: C_DONE, ..zeroed() }));
    let object = load_class(b"java/lang/Object");
    set_super(k, object);
    k.vt = (*object).vt;
    k.nvt = (*object).nvt;
    register(k);
    publish();
    (*e).arr = k;
    k
}

/// Array of primitives. Its element is a pseudo-class named after the descriptor letter.
unsafe fn primitive_array(t: u8) -> *mut Class {
    if let Some(&k) = tables().prims.get(&t) { return k; }
    let elem = Box::leak(Box::new(Class { name: symbol(&[t]), etype: t, state: C_DONE, depth: 99, ..zeroed() }));
    let k = arrayof(elem);
    (*k).etype = t;
    (*k).kind = 0;
    (*k).eshift = type_size(t).trailing_zeros() as u8;
    tables().prims.insert(t, k);
    k
}

/// Class object of a primitive type, or of void.
pub unsafe fn primitive(t: u8) -> *mut Class { (*primitive_array(t)).elem }

/// Class from the bytes of a class file, generated or read by the program.
pub unsafe fn define(b: &[u8]) -> *mut Class {
    let _held = hold();
    let b = Box::leak(b.to_vec().into_boxed_slice());
    match parse(b) {
        Ok(k) => { tables().defined.insert((*k).name, b); k }
        Err(Malformed) => {
            if vm.exc.is_null() { throw("java/lang/ClassFormatError", None); }
            null_mut()
        }
    }
}

/// Bytes of the class file of a loaded class.
pub unsafe fn class_bytes(k: *mut Class) -> Option<&'static [u8]> {
    tables().defined.get(&(*k).name).copied().or_else(|| zip::find(bytes_of((*k).name), true))
}

/// Loads a class by internal name: `a/B`, `[I` or `[La/B;`.
/// Returns null with a pending exception when it cannot be found.
pub unsafe fn load_class(name: &[u8]) -> *mut Class {
    let _held = hold();
    let s = symbol(name);
    if let Some(&k) = tables().classes.get(&s) { return k; }
    if name[0] == b'[' {
        let elem = match name[1] {
            b'[' => load_class(&name[1..]),
            b'L' => load_class(&name[2..name.len() - 1]),
            t => return primitive_array(t),
        };
        return if elem.is_null() { elem } else { arrayof(elem) };
    }
    let shown = String::from_utf8_lossy(name);
    let why = match zip::find(name, true) {
        Some(b) => match parse(b) {
            Ok(k) => return k,
            Err(Malformed) if !vm.exc.is_null() => return null_mut(),
            Err(Malformed) => format!("{shown} (malformed class file)"),
        },
        None => shown.into_owned(),
    };
    if vm.throwable.is_null() { crate::fatal(&format!("class not found: {why}")); }
    throw("java/lang/NoClassDefFoundError", Some(&why));
    null_mut()
}

/// Class named by a constant pool entry, resolved on first use.
pub unsafe fn cpclass(k: *mut Class, i: c_int) -> *mut Class {
    let c = (*k).cp.add(i as usize);
    let _held = hold();
    if (*c).tag == 7 {
        let r = load_class(bytes((*(*k).cp.add((*c).x as usize)).v.s));
        if r.is_null() { return r; }
        (*c).v.k = r;
        (*c).tag = 107;
    }
    (*c).v.k
}

pub fn non_null<T>(p: *mut T) -> Option<*mut T> { (!p.is_null()).then_some(p) }
/// The class itself, then its superclasses.
fn lineage(k: *mut Class) -> impl Iterator<Item = *mut Class> {
    std::iter::successors(Some(k), |&c| non_null(unsafe { (*c).sup }))
}

/// Is `s` the class `t`, or a subclass or implementation of it?
pub unsafe fn is_a(s: *mut Class, t: *mut Class) -> bool {
    if s == t {
        true
    } else if (*t).flags & ACC_INTERFACE != 0 {
        Class::interfaces(s).contains(&t)
    } else if !(*t).elem.is_null() {
        !(*s).elem.is_null() && (*s).etype == 0 && (*t).etype == 0 && is_a((*s).elem, (*t).elem)
    } else if (*t).depth < 8 {
        (*s).supers[(*t).depth as usize] == t
    } else {
        lineage(s).any(|c| c == t)
    }
}

pub unsafe fn findf(k: *mut Class, name: *const c_char, desc: *const c_char) -> *mut Field {
    for c in lineage(k) {
        if let Some(f) = Class::fields(c).iter_mut().find(|f| f.name == name && (desc.is_null() || f.desc == desc)) { return f; }
    }
    for &i in Class::interfaces(k).iter() {
        if let Some(f) = Class::fields(i).iter_mut().find(|f| f.name == name) { return f; }
    }
    null_mut()
}
pub unsafe fn find_field(k: *mut Class, name: &str) -> *mut Field { findf(k, symbol(name.as_bytes()), null()) }

unsafe fn own_method(c: *mut Class, name: *const c_char, desc: *const c_char) -> Option<*mut Method> {
    Class::methods(c).iter_mut().find(|m| m.name == name && m.desc == desc).map(|m| m as *mut Method)
}
unsafe fn is_abstract(m: *mut Method) -> bool { (*m).flags & ACC_ABSTRACT != 0 }

/// Method resolution: superclasses first, then the most specific interface method.
pub unsafe fn findm(k: *mut Class, name: *const c_char, desc: *const c_char) -> *mut Method {
    for c in lineage(k) {
        if let Some(m) = own_method(c, name, desc) { return m; }
    }
    let mut best: *mut Method = null_mut();
    for &i in Class::interfaces(k).iter() {
        let Some(m) = own_method(i, name, desc) else { continue };
        if (*m).flags & ACC_STATIC != 0 { continue; }
        if best.is_null() || (is_abstract(best) && !is_abstract(m)) || (!is_abstract(m) && is_a((*m).cls, (*best).cls)) { best = m; }
    }
    best
}

/// Implementation of interface method `im` for receiver class `k`, or null.
unsafe fn lookup(k: *mut Class, im: *mut Method) -> *mut Method {
    if let Some(&m) = tables().itable.get(&(k, im)) { return m; }
    let (name, desc) = ((*im).name, (*im).desc);
    let concrete = |m: &*mut Method| (**m).flags & (ACC_STATIC | ACC_PRIVATE | ACC_ABSTRACT) == 0;
    let mut m = lineage(k).filter_map(|c| own_method(c, name, desc)).find(concrete).unwrap_or(null_mut());
    if m.is_null() {
        m = findm(k, name, desc);
        if !m.is_null() && is_abstract(m) {
            // An abstract class may redeclare a method that an interface implements.
            for &i in Class::interfaces(k).iter() {
                let Some(x) = own_method(i, name, desc) else { continue };
                if (*x).flags & (ACC_ABSTRACT | ACC_STATIC) == 0 && (is_abstract(m) || is_a((*x).cls, (*m).cls)) { m = x; }
            }
        }
    }
    tables().itable.insert((k, im), m);
    m
}

/// Same, through the inline cache of a call site. The last entry is recycled when the cache is full.
pub unsafe fn icfind(site: *mut ICall, k: *mut Class) -> *mut Method {
    // For sites that see many classes: a small table per carrier, before the big one.
    let im = (*site).im;
    let recent = &mut (*context()).recent[(k as usize >> 4 ^ im as usize >> 5) % RECENT];
    if recent.k == k && recent.im == im && (*site).n >= 4 {
        // Others may be reading entries in use: only a program with one thread replaces the last one.
        if !multi() { (*site).e[3] = ICallEntry { k, m: recent.m }; }
        return recent.m;
    }
    let _held = hold();
    let ic = &mut *site;
    if let Some(e) = ic.e.iter().find(|e| e.k == k) { return e.m; }
    let m = lookup(k, im);
    if m.is_null() { return m; }
    *recent = Recent { k, im, m };
    if ic.n < 4 || !multi() {
        let e = &mut ic.e[ic.n.min(3) as usize];
        e.m = m;
        publish();
        (&raw mut e.k).write_volatile(k);
        if ic.n < 100 { ic.n += 1; }
    }
    m
}

// ---- Linking

/// Fills in argument slots, return type and entry point.
pub unsafe fn method_init(m: *mut Method) {
    let m = &mut *m;
    m.nslots = (m.flags & ACC_STATIC == 0) as u16;
    let mut d = &bytes(m.desc)[1..];
    while d[0] != b')' {
        let (t, rest) = desc_type(d);
        m.nslots += if matches!(t, b'J' | b'D') { 2 } else { 1 };
        d = rest;
    }
    let (t, _) = desc_type(&d[1..]);
    m.ret = (if matches!(t, b'J' | b'F' | b'D' | b'A' | b'V') { t } else { b'I' }) as c_char;
    m.jcode = if m.func.is_some() { jstub_native } else { jstub_enter };
    m.vidx = -1;
}

/// Assigns field offsets, largest first; a 4-byte field fills the hole before the first 8-byte one.
unsafe fn layout_fields(k: *mut Class) {
    let s = (*k).sup;
    let mut end = if s.is_null() { HDR } else { (*s).isize };
    let mut refs = if s.is_null() { vec![] } else { slice((*s).refs, (*s).nrefs).to_vec() };
    let mut todo: Vec<(&mut Field, u8)> = Class::fields(k).iter_mut().filter(|f| f.flags & ACC_STATIC == 0).map(|f| { let t = bytes(f.desc)[0]; (f, t) }).collect();
    let mut place = |f: &mut Field, t: u8, end: &mut u32| {
        let size = type_size(t);
        *end = end.next_multiple_of(size);
        f.off = *end;
        *end += size;
        if type_index(t) == 7 { refs.push(f.off); }
    };
    if end % 8 == 4 && todo.iter().any(|(_, t)| type_size(*t) == 8) {
        if let Some(i) = todo.iter().position(|(_, t)| type_size(*t) == 4) {
            let (f, t) = todo.remove(i);
            place(f, t, &mut end);
        }
    }
    todo.sort_by_key(|(_, t)| std::cmp::Reverse(type_size(*t)));
    for (f, t) in todo { place(f, t, &mut end); }
    (*k).isize = end;
    (*k).nrefs = refs.len() as c_int;
    (*k).kind = !refs.is_empty() as u8;
    (*k).refs = leak(refs);
}

unsafe fn build_vtable(k: *mut Class) {
    let s = (*k).sup;
    let mut vt = if s.is_null() { vec![] } else { slice((*s).vt, (*s).nvt).to_vec() };
    if (*k).flags & ACC_INTERFACE == 0 {
        for m in Class::methods(k) {
            if m.flags & (ACC_STATIC | ACC_PRIVATE) != 0 || bytes(m.name)[0] == b'<' { continue; }
            match vt.iter().position(|&v| (*v).name == m.name && (*v).desc == m.desc) {
                Some(i) => {
                    (*vt[i]).over = 1; // the JIT must stop assuming it is the only implementation
                    vt[i] = m;
                    m.vidx = i as i16;
                }
                None => {
                    m.vidx = vt.len() as i16;
                    vt.push(m);
                }
            }
        }
    }
    (*k).nvt = vt.len() as c_int;
    (*k).vt = leak(vt);
}

pub unsafe fn link_class(k: *mut Class) {
    let mut all: Vec<*mut Class> = if (*k).sup.is_null() { vec![] } else { Class::interfaces((*k).sup).to_vec() };
    for &i in slice((*k).ifs, (*k).nifs).iter() {
        for x in std::iter::once(i).chain(Class::interfaces(i).iter().copied()) {
            if !all.contains(&x) { all.push(x); }
        }
    }
    (*k).nall = all.len() as c_int;
    (*k).allif = leak(all);
    layout_fields(k);
    build_vtable(k);
    register(k);
}

// ---- Class files

struct Malformed;
type Parsed<T> = Result<T, Malformed>;

/// Bounds-checked big-endian cursor.
struct Reader { b: &'static [u8], at: usize }
impl Reader {
    fn take(&mut self, n: usize) -> Parsed<&'static [u8]> {
        let r = self.b.get(self.at..self.at + n).ok_or(Malformed)?;
        self.at += n;
        Ok(r)
    }
    fn u8(&mut self) -> Parsed<u8> { Ok(self.take(1)?[0]) }
    fn u16(&mut self) -> Parsed<u16> { Ok(u16::from_be_bytes(self.take(2)?.try_into().map_err(|_| Malformed)?)) }
    fn u32(&mut self) -> Parsed<u32> { Ok(u32::from_be_bytes(self.take(4)?.try_into().map_err(|_| Malformed)?)) }
    /// Reads a table of attributes, handing the content of each to `f`.
    fn attributes(&mut self, cp: &[Cp], mut f: impl FnMut(&[u8], Reader) -> Parsed<()>) -> Parsed<()> {
        for _ in 0..self.u16()? {
            let name = utf8(cp, self.u16()?)?;
            let n = self.u32()? as usize;
            f(bytes_of(name), Reader { b: self.take(n)?, at: 0 })?;
        }
        Ok(())
    }
}
fn bytes_of(s: *const c_char) -> &'static [u8] { unsafe { bytes(s) } }
fn utf8(cp: &[Cp], i: u16) -> Parsed<*const c_char> {
    match cp.get(i as usize) { Some(c) if c.tag == 1 => Ok(unsafe { c.v.s }), _ => Err(Malformed) }
}

fn read_constant_pool(r: &mut Reader) -> Parsed<Vec<Cp>> {
    let n = r.u16()? as usize;
    let mut cp: Vec<Cp> = vec![zeroed(); n];
    let mut i = 1;
    while i < n {
        let mut c: Cp = zeroed();
        c.tag = r.u8()?;
        match c.tag {
            1 => { let n = r.u16()? as usize; c.v.s = symbol(r.take(n)?); }
            3 | 4 => c.v.i = r.u32()? as i32,
            5 | 6 => c.v.j = ((r.u32()? as u64) << 32 | r.u32()? as u64) as i64,
            7 | 8 | 16 | 19 | 20 => c.x = r.u16()?,
            15 => { c.x = r.u8()? as u16; c.y = r.u16()?; }
            9 | 10 | 11 | 12 | 17 | 18 => { c.x = r.u16()?; c.y = r.u16()?; }
            _ => return Err(Malformed),
        }
        cp[i] = c;
        i += if matches!(c.tag, 5 | 6) { 2 } else { 1 };
    }
    Ok(cp)
}

unsafe fn read_code(m: &mut Method, cp: &[Cp], mut a: Reader) -> Parsed<()> {
    m.ms = a.u16()?;
    m.ml = a.u16()?;
    m.clen = a.u32()?;
    m.code = a.take(m.clen as usize)?.as_ptr();
    let mut ex = vec![];
    for _ in 0..a.u16()? { ex.push(Exc { start: a.u16()?, end: a.u16()?, handler: a.u16()?, ty: a.u16()? }); }
    m.nex = ex.len() as c_int;
    m.ex = leak(ex);
    a.attributes(cp, |name, mut l| {
        if name == b"LineNumberTable" {
            m.nlines = l.u16()? as c_int;
            m.lines = l.take(m.nlines as usize * 4)?.as_ptr();
        }
        Ok(())
    })
}

unsafe fn parse(b: &'static [u8]) -> Parsed<*mut Class> {
    let mut r = Reader { b, at: 0 };
    if r.u32()? != 0xCAFE_BABE { return Err(Malformed); }
    r.u32()?; // version
    let cp = read_constant_pool(&mut r)?;
    let n = cp.len();
    let k: *mut Class = Box::leak(Box::new(Class { cp: leak(cp), ..zeroed() }));
    let cp = std::slice::from_raw_parts((*k).cp, n);
    let class = move |i: u16| if cp.get(i as usize).is_some_and(|c| c.tag == 7 || c.tag == 107) { Ok(cpclass(k, i as c_int)) } else { Err(Malformed) };

    (*k).flags = r.u16()?;
    (*k).name = utf8(cp, cp.get(r.u16()? as usize).ok_or(Malformed)?.x)?;
    let sup = r.u16()?;
    let sup = if sup == 0 { null_mut() } else { let s = class(sup)?; if s.is_null() { return Err(Malformed); } s };
    set_super(k, sup);
    let mut ifs = vec![];
    for _ in 0..r.u16()? {
        let i = class(r.u16()?)?;
        if i.is_null() { return Err(Malformed); }
        ifs.push(i);
    }
    (*k).nifs = ifs.len() as c_int;
    (*k).ifs = leak(ifs);

    let mut fields = vec![];
    for _ in 0..r.u16()? {
        let mut f = Field { flags: r.u16()?, name: utf8(cp, r.u16()?)?, desc: utf8(cp, r.u16()?)?, off: 0, cls: k, sv: Val::ZERO };
        r.attributes(cp, |name, mut a| {
            if name != b"ConstantValue" || f.flags & ACC_STATIC == 0 { return Ok(()); }
            let c = cp.get(a.u16()? as usize).ok_or(Malformed)?;
            f.sv = match c.tag {
                8 => Val::obj(intern(newstr(utf8(cp, c.x)?))),
                3 | 4 => Val::int(c.v.i),
                _ => Val::long(c.v.j),
            };
            Ok(())
        })?;
        fields.push(f);
    }
    (*k).nf = fields.len() as c_int;
    (*k).fields = leak(fields);

    let mut methods = vec![];
    for _ in 0..r.u16()? {
        let mut m = Method { cls: k, flags: r.u16()?, name: utf8(cp, r.u16()?)?, desc: utf8(cp, r.u16()?)?, ..zeroed() };
        r.attributes(cp, |name, a| if name == b"Code" { read_code(&mut m, cp, a) } else { Ok(()) })?;
        if m.flags & ACC_NATIVE != 0 {
            m.func = native::find(bytes((*k).name), bytes(m.name));
            m.locked = native::needs_lock(bytes((*k).name), bytes(m.name));
            if m.func.is_none() { eprintln!("mjvm: missing native {}.{}{}", text((*k).name), text(m.name), text(m.desc)); }
        }
        m.isclinit = (bytes(m.name) == b"<clinit>") as u8;
        method_init(&mut m);
        methods.push(m);
    }
    (*k).nm = methods.len() as c_int;
    (*k).methods = leak(methods);

    r.attributes(cp, |name, mut a| {
        match name {
            b"SourceFile" => (*k).src = utf8(cp, a.u16()?)?,
            b"BootstrapMethods" => (*k).bsm = a.b[2..].as_ptr(),
            _ => {}
        }
        Ok(())
    })?;
    link_class(k);
    Ok(k)
}

/// The java.lang.Class object of a class.
pub unsafe fn mirror(k: *mut Class) -> *mut Obj {
    if (*k).mirror.is_null() {
        let _held = hold();
        if !(*k).mirror.is_null() { return (*k).mirror; }
        let o = alloc(vm.class_c, (*vm.class_c).isize);
        *Obj::field::<i64>(o, vm.ocptr) = k as i64;
        publish();
        (*k).mirror = o;
    }
    (*k).mirror
}

// ---- Strings

/// UTF-16 content of a java.lang.String.
pub unsafe fn chars<'a>(s: *mut Obj) -> &'a [u16] { Obj::slice(*Obj::field::<*mut Obj>(s, vm.oval)) }

/// New string from UTF-16, or null when the heap is full.
pub unsafe fn string16(c: &[u16]) -> *mut Obj {
    let a = newarr(vm.chars, c.len() as i32);
    if a.is_null() { return a; }
    Obj::slice::<u16>(a).copy_from_slice(c);
    let s = alloc(vm.string, (*vm.string).isize);
    if !s.is_null() { *Obj::field(s, vm.oval) = a; }
    s
}
pub unsafe fn string(s: &str) -> *mut Obj { string16(&s.encode_utf16().collect::<Vec<_>>()) }

/// New string from a constant pool entry: "modified UTF-8", where surrogates are encoded one by one.
pub unsafe fn newstr(s: *const c_char) -> *mut Obj {
    let b = bytes(s);
    if let Ok(s) = std::str::from_utf8(b) { return string(s); }
    let (mut v, mut i) = (Vec::with_capacity(b.len()), 0);
    let low = |i: usize| b.get(i).map_or(0, |&x| x as u16 & 63);
    while i < b.len() {
        let c = b[i] as u16;
        let (unit, n) = if c < 0x80 { (c, 1) } else if c < 0xE0 { ((c & 31) << 6 | low(i + 1), 2) } else { ((c & 15) << 12 | low(i + 1) << 6 | low(i + 2), 3) };
        v.push(unit);
        i += n;
    }
    string16(&v)
}

/// The unique instance of a string with the same content.
pub unsafe fn intern(s: *mut Obj) -> *mut Obj { let _held = hold(); *tables().strings.entry(chars(s).to_vec()).or_insert(s) }

/// Rust copy of a Java string; "null" for null.
pub unsafe fn to_rust(s: *mut Obj) -> String { if s.is_null() { "null".into() } else { String::from_utf16_lossy(chars(s)) } }

/// Creates an exception without running its constructor, and makes it pending.
pub unsafe fn throw(class: &str, msg: Option<&str>) {
    let _held = hold();
    let k = load_class(class.as_bytes());
    if k.is_null() { return; }
    let o = alloc(k, (*k).isize);
    if o.is_null() { native::flush(); crate::fatal("heap exhausted"); }
    if let Some(m) = msg { *Obj::field(o, vm.omsg) = string(m); }
    native::fill_trace(o);
    vm.exc = o;
}
