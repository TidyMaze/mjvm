//! Calls to `MethodHandle.invoke`, `VarHandle.get` and the like accept any arguments: the descriptor is that of the call.
//! Each kind of call gets a small generated class, whose method boxes the arguments and calls `java.lang.invoke.Bridge`.

use crate::class::{define, findm, symbol};
use crate::translate::split_desc;
use crate::vm::{text, Global, Method};
use std::collections::HashMap;
use std::ffi::c_char;

/// Primitive descriptor, wrapper class and primitive name.
const WRAPPERS: [(u8, &str, &str); 8] = [
    (b'Z', "Boolean", "boolean"), (b'B', "Byte", "byte"), (b'C', "Character", "char"), (b'S', "Short", "short"),
    (b'I', "Integer", "int"), (b'J', "Long", "long"), (b'F', "Float", "float"), (b'D', "Double", "double"),
];
fn wrapper(d: &[u8]) -> Option<(char, &'static str, &'static str)> {
    WRAPPERS.iter().find(|w| w.0 == d[0]).map(|w| (w.0 as char, w.1, w.2))
}

/// Just enough of a class writer.
#[derive(Default)]
struct Writer { pool: Vec<u8>, count: u16, code: Vec<u8> }
impl Writer {
    fn entry(&mut self, tag: u8, data: &[u8]) -> u16 {
        self.pool.push(tag);
        self.pool.extend(data);
        self.count += 1;
        self.count
    }
    fn pair(&mut self, tag: u8, a: u16, b: u16) -> u16 { self.entry(tag, &[a.to_be_bytes(), b.to_be_bytes()].concat()) }
    fn utf8(&mut self, s: &[u8]) -> u16 { self.entry(1, &[&(s.len() as u16).to_be_bytes(), s].concat()) }
    fn class(&mut self, name: &[u8]) -> u16 { let n = self.utf8(name); self.entry(7, &n.to_be_bytes()) }
    fn method(&mut self, class: &str, name: &str, desc: &str) -> u16 {
        let (c, n, d) = (self.class(class.as_bytes()), self.utf8(name.as_bytes()), self.utf8(desc.as_bytes()));
        let name_type = self.pair(12, n, d);
        self.pair(10, c, name_type)
    }
    fn op(&mut self, op: u8, operand: u16) { self.code.push(op); self.code.extend(operand.to_be_bytes()); }
}

/// Is this method called with the descriptor of the call site?
pub fn is_polymorphic(class: &[u8], method: &[u8]) -> bool {
    match class {
        b"java/lang/invoke/MethodHandle" => matches!(method, b"invoke" | b"invokeExact"),
        b"java/lang/invoke/VarHandle" => [&b"get"[..], b"set", b"compareAnd", b"weakCompareAnd"].iter().any(|p| method.starts_with(p)),
        _ => false,
    }
}

/// Static method that takes the handle, then the arguments described by `desc`.
/// Null with a pending exception on failure.
pub unsafe fn method(name: *const c_char, desc: *const c_char) -> *mut Method {
    let _held = crate::cores::hold();
    static BRIDGES: Global<Option<HashMap<(usize, usize), usize>>> = Global::new(None);
    let known = BRIDGES.get().get_or_insert_with(HashMap::new);
    let key = (name as usize, desc as usize); // both are interned
    if let Some(&m) = known.get(&key) { return m as *mut Method; }
    let full = format!("(Ljava/lang/Object;{}", &text(desc)[1..]);
    let class_name = format!("java/lang/invoke/$Bridge{}", known.len());
    let k = define(&class_file(&class_name, &text(name), &full));
    if k.is_null() { return std::ptr::null_mut(); }
    let m = findm(k, symbol(b"call"), symbol(full.as_bytes()));
    known.insert(key, m as usize);
    m
}

fn class_file(class_name: &str, name: &str, desc: &str) -> Vec<u8> {
    let (params, ret) = split_desc(desc.as_bytes());
    let mut w = Writer::default();
    let string = w.utf8(name.as_bytes());
    let string = w.entry(8, &string.to_be_bytes());
    w.code.push(42); // aload_0
    w.op(19, string); // ldc_w
    w.op(17, params.len() as u16 - 1); // sipush
    let object = w.class(b"java/lang/Object");
    w.op(189, object); // anewarray
    let mut local = 1u16;
    for (i, p) in params[1..].iter().enumerate() {
        w.code.push(89); // dup
        w.op(17, i as u16);
        let load = match p[0] { b'J' => 22, b'F' => 23, b'D' => 24, b'L' | b'[' => 25, _ => 21 };
        w.code.push(196); // wide
        w.op(load, local);
        local += 1 + matches!(p[0], b'J' | b'D') as u16;
        if let Some((t, class, _)) = wrapper(p) {
            let m = w.method(&format!("java/lang/{class}"), "valueOf", &format!("({t})Ljava/lang/{class};"));
            w.op(184, m);
        }
        w.code.push(83); // aastore
    }
    let m = w.method("java/lang/invoke/Bridge", "call", "(Ljava/lang/Object;Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/Object;");
    w.op(184, m);
    match (ret[0], wrapper(ret)) {
        (b'V', _) => w.code.push(177),
        (t, Some((d, class, primitive))) => {
            // `Bridge` widens numbers: a handle may return an int where the call expects a long.
            let class = format!("java/lang/{class}");
            let string = w.utf8(&[t]);
            let string = w.entry(8, &string.to_be_bytes());
            w.op(19, string);
            let m = w.method("java/lang/invoke/Bridge", "result", "(Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/Object;");
            w.op(184, m);
            let c = w.class(class.as_bytes());
            w.op(192, c); // checkcast
            let m = w.method(&class, &format!("{primitive}Value"), &format!("(){d}"));
            w.op(182, m);
            w.code.push(match t { b'J' => 173, b'F' => 174, b'D' => 175, _ => 172 });
        }
        (t, None) => {
            let c = w.class(if t == b'[' { ret } else { &ret[1..ret.len() - 1] });
            w.op(192, c);
            w.code.push(176);
        }
    }
    let (this, code, n, d) = (w.class(class_name.as_bytes()), w.utf8(b"Code"), w.utf8(b"call"), w.utf8(desc.as_bytes()));
    let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 50];
    let u16s = |out: &mut Vec<u8>, v: &[u16]| v.iter().for_each(|x| out.extend(x.to_be_bytes()));
    u16s(&mut out, &[w.count + 1]);
    out.extend(&w.pool);
    u16s(&mut out, &[0x1021, this, object, 0, 0, 1, 0x9, n, d, 1, code]);
    out.extend((w.code.len() as u32 + 12).to_be_bytes());
    u16s(&mut out, &[8, local]);
    out.extend((w.code.len() as u32).to_be_bytes());
    out.extend(&w.code);
    u16s(&mut out, &[0, 0, 0]);
    out
}
