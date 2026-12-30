package java.lang.reflect;
import java.io.*; import java.util.*;
/** Calls and field accesses go through small classes generated here, so the VM and its JIT see ordinary code. */
public abstract class Accessor {
  public abstract Object $call(Object o, Object[] a) throws Throwable;
  private static int serial;
  private static final String[] BOX = { "Boolean", "boolean", "Byte", "byte", "Character", "char", "Short", "short", "Integer", "int", "Long", "long", "Float", "float", "Double", "double" };
  static int box(char t) { return "ZBCSIJFD".indexOf(t) * 2; }

  /** Just enough of a class writer: constant pool, and code as bytes. */
  static final class Writer {
    final ByteArrayOutputStream pool = new ByteArrayOutputStream(), code = new ByteArrayOutputStream(), methods = new ByteArrayOutputStream(); int n = 1, count; final Map<String, Integer> known = new HashMap<>();
    static void u2(ByteArrayOutputStream o, int v) { o.write(v >> 8); o.write(v); }
    static void u4(ByteArrayOutputStream o, int v) { u2(o, v >> 16); u2(o, v); }
    int utf(String s) { Integer i = known.get("u" + s); if (i != null) return i; byte[] b = s.getBytes(); pool.write(1); u2(pool, b.length); pool.write(b, 0, b.length); known.put("u" + s, n); return n++; }
    int cls(String s) { Integer i = known.get("c" + s); if (i != null) return i; int u = utf(s); pool.write(7); u2(pool, u); known.put("c" + s, n); return n++; }
    int ref(int tag, String c, String name, String d) { int a = cls(c), x = utf(name), y = utf(d); pool.write(12); u2(pool, x); u2(pool, y); int nt = n++; pool.write(tag); u2(pool, a); u2(pool, nt); return n++; }
    void op(int... b) { for (int x : b) code.write(x); }
    void op2(int o, int v) { code.write(o); u2(code, v); }
    void unbox(String d) { char t = d.charAt(0); if (t == 'L' || t == '[') { op2(192, cls(t == '[' ? d : d.substring(1, d.length() - 1))); return; } int k = Accessor.box(t); op2(192, cls("java/lang/" + BOX[k])); op2(182, ref(10, "java/lang/" + BOX[k], BOX[k + 1] + "Value", "()" + t)); }
    void box(String d) { char t = d.charAt(0); if (t == 'V') op(1); else if (t != 'L' && t != '[') op2(184, ref(10, "java/lang/" + BOX[Accessor.box(t)], "valueOf", "(" + t + ")Ljava/lang/" + BOX[Accessor.box(t)] + ";")); }
    void method(int flags, String name, String d, int stack, int locals) { u2(methods, flags); u2(methods, utf(name)); u2(methods, utf(d)); u2(methods, 1); u2(methods, utf("Code")); u4(methods, 12 + code.size()); u2(methods, stack); u2(methods, locals); u4(methods, code.size()); byte[] b = code.toByteArray(); methods.write(b, 0, b.length); u4(methods, 0); code.reset(); count++; }
    Class<?> define(String name, String sup, String... ifs) { ByteArrayOutputStream o = new ByteArrayOutputStream(); int me = cls(name), s = cls(sup); int[] is = new int[ifs.length]; for (int i = 0; i < is.length; i++) is[i] = cls(ifs[i]); u4(o, 0xCAFEBABE); u4(o, 50); u2(o, n); byte[] b = pool.toByteArray(); o.write(b, 0, b.length); u2(o, 0x1021); u2(o, me); u2(o, s); u2(o, is.length); for (int i : is) u2(o, i); u2(o, 0); u2(o, count); b = methods.toByteArray(); o.write(b, 0, b.length); u2(o, 0); return Class.define0(o.toByteArray()); }
  }
  static String name() { synchronized (Accessor.class) { return "java/lang/reflect/$Generated" + ++serial; } }
  static List<String> split(String d) { List<String> l = new ArrayList<>(); int i = 1; while (d.charAt(i) != ')') { int j = i; while (d.charAt(j) == '[') j++; j = d.charAt(j) == 'L' ? d.indexOf(';', j) + 1 : j + 1; l.add(d.substring(i, j)); i = j; } return l; }
  static final String CALL = "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;";
  private static Accessor finish(Writer w, int stack) { w.op(176); w.method(1, "$call", CALL, stack, 3); return (Accessor) w.define(name(), "java/lang/reflect/Accessor").allocate0(); }

  static Accessor method(Class<?> c, ClassFile.Info m) {
    Writer w = new Writer(); String k = c.isArray() ? "java/lang/Object" : c.getName().replace('.', '/'); boolean init = m.name.equals("<init>"), st = (m.flags & 8) != 0, itf = c.isInterface();
    if (init) { w.op2(187, w.cls(k)); w.op(89); } else if (!st) { w.op(43); w.op2(192, w.cls(k)); }
    int i = 0, slots = 0; for (String t : split(m.desc)) { w.op(44); w.op2(17, i++); w.op(50); w.unbox(t); slots += t.equals("J") || t.equals("D") ? 2 : 1; }
    int r = w.ref(itf ? 11 : 10, k, m.name, m.desc); if (st) w.op2(184, r); else if (init || (m.flags & 2) != 0) w.op2(183, r); else if (itf) { w.op2(185, r); w.op(slots + 1, 0); } else w.op2(182, r);
    if (!init) w.box(m.desc.substring(m.desc.indexOf(')') + 1)); return finish(w, slots + 5);
  }
  static Accessor field(Class<?> c, ClassFile.Info f, boolean set) {
    Writer w = new Writer(); String k = c.getName().replace('.', '/'); boolean st = (f.flags & 8) != 0; if (!st) { w.op(43); w.op2(192, w.cls(k)); } int r = w.ref(9, k, f.name, f.desc);
    if (set) { w.op(44, 3, 50); w.unbox(f.desc); w.op2(st ? 179 : 181, r); w.op(1); } else { w.op2(st ? 178 : 180, r); w.box(f.desc); } return finish(w, 5);
  }
  /** Runs the static initializer of a class: that of a superclass runs before a subclass is instantiated. */
  public static void initialize(Class<?> c) { if (c.initialized0() || c.isInterface() || c.isArray() || c.isPrimitive()) return; Writer w = new Writer(); String n = name(); w.op2(187, w.cls(n)); w.op(176); w.method(1, "$call", CALL, 2, 3);
    Class<?> s = w.define(n + "i", "java/lang/reflect/Accessor"); Writer v = new Writer(); v.define(n, c.getName().replace('.', '/')); try { ((Accessor) s.allocate0()).$call(null, null); } catch (Throwable t) { Accessor.<RuntimeException>sneaky(t); } }
  static <T extends Throwable> void sneaky(Throwable t) throws T { throw (T) t; }

  /** Checks an argument, and widens it if the parameter is a larger primitive. */
  static Object convert(Object o, Class<?> to) {
    char t = (char) to.primitive1(); if (t == 0) { if (o != null && !to.isInstance(o)) throw new IllegalArgumentException("argument type mismatch"); return o; }
    char f = o instanceof Integer ? 'I' : o instanceof Boolean ? 'Z' : o instanceof Long ? 'J' : o instanceof Double ? 'D' : o instanceof Float ? 'F' : o instanceof Character ? 'C' : o instanceof Byte ? 'B' : o instanceof Short ? 'S' : 0;
    if (f == t) return o; if (f == 0 || f == 'Z' || t == 'Z') throw new IllegalArgumentException("argument type mismatch"); Number n = f == 'C' ? (Number) (int) (Character) o : (Number) o; int a = "BSIJFD".indexOf(f == 'C' ? 'S' : f), b = "BSIJFD".indexOf(t);
    if (b < 0 || a > b || f == 'C' && b < 2) throw new IllegalArgumentException("argument type mismatch"); return switch (t) { case 'S' -> (Object) n.shortValue(); case 'I' -> (Object) n.intValue(); case 'J' -> (Object) n.longValue(); case 'F' -> (Object) n.floatValue(); default -> (Object) n.doubleValue(); };
  }
  static Object[] convert(Object[] a, Class<?>[] t) { int n = a == null ? 0 : a.length; if (n != t.length) throw new IllegalArgumentException("wrong number of arguments: " + n + " expected: " + t.length); if (n == 0) return a; Object[] r = new Object[n]; for (int i = 0; i < n; i++) { if (a[i] == null && t[i].isPrimitive()) throw new NullPointerException(); r[i] = convert(a[i], t[i]); } return r; }
}
