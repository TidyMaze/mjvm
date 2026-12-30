package java.lang.invoke;
import java.lang.reflect.*; import java.util.concurrent.atomic.Cells;
/** A field, or an array element when the field is null. All accesses are as strong as volatile ones. Values travel as raw bits. */
public final class VarHandle {
  private final Class<?> owner, type; private final boolean isStatic; private final long at; private final int size; private final char kind;
  VarHandle(Field f, Class<?> t) { type = t; size = Cells.size(t); kind = t.isPrimitive() ? (char) t.primitive1() : 'L'; owner = f == null ? null : f.getDeclaringClass(); isStatic = f != null && Modifier.isStatic(f.getModifiers()); at = f == null ? Cells.ELEMENTS : Cells.offset(f); }
  public Class<?> varType() { return type; } public static void fullFence() { Cells.fence(); } public static void acquireFence() { Cells.fence(); } public static void releaseFence() { Cells.fence(); } public static void loadLoadFence() { Cells.fence(); } public static void storeStoreFence() { Cells.fence(); }

  private long bits(Object v) { v = Bridge.as(v, type); return switch (kind) { case 'Z' -> (Boolean) v ? 1 : 0; case 'C' -> (short) (char) (Character) v; case 'F' -> Float.floatToRawIntBits((Float) v); case 'D' -> Double.doubleToRawLongBits((Double) v); default -> ((Number) v).longValue(); }; }
  private Object value(long b) { return switch (kind) { case 'Z' -> (Object) (b != 0); case 'B' -> (Object) (byte) b; case 'C' -> (Object) (char) b; case 'S' -> (Object) (short) b; case 'I' -> (Object) (int) b; case 'F' -> (Object) Float.intBitsToFloat((int) b); case 'D' -> (Object) Double.longBitsToDouble(b); default -> (Object) b; }; }

  /** Called with the name of a method such as `getAndAdd`, whatever the memory order in it. */
  Object access(String name, Object[] a) throws Throwable {
    Object o = null; long at = this.at; int k = 0;
    if (owner == null) { o = java.util.Objects.requireNonNull(a[0]); int i = (Integer) a[1]; if (i < 0 || i >= Array.getLength(o)) throw new ArrayIndexOutOfBoundsException("Index " + i + " out of bounds for length " + Array.getLength(o)); at += (long) i * Cells.scale(type); k = 2; }
    else if (!isStatic) { o = owner.cast(java.util.Objects.requireNonNull(a[0])); k = 1; }
    if (kind == 'L') return reference(name, a, o, at, k);
    if (name.startsWith("set")) { Cells.put(o, at, size, bits(a[k])); return null; }
    if (a.length == k) return value(Cells.get(o, at, size));
    long x = bits(a[k]);
    if (name.startsWith("compareAndExchange")) { long y = bits(a[k + 1]), v; do if ((v = Cells.get(o, at, size)) != x) return value(v); while (!Cells.cas(o, at, size, x, y)); return value(x); }
    if (name.contains("ompareAndSet")) return Cells.cas(o, at, size, x, bits(a[k + 1]));
    for (;;) { long v = Cells.get(o, at, size); if (Cells.cas(o, at, size, v, name.startsWith("getAndSet") ? x : name.startsWith("getAndAdd") ? sum(v, x) : name.startsWith("getAndBitwiseOr") ? v | x : name.startsWith("getAndBitwiseAnd") ? v & x : v ^ x)) return value(v); }
  }
  private long sum(long v, long x) { return kind == 'F' ? Float.floatToRawIntBits(Float.intBitsToFloat((int) v) + Float.intBitsToFloat((int) x)) : kind == 'D' ? Double.doubleToRawLongBits(Double.longBitsToDouble(v) + Double.longBitsToDouble(x)) : v + x; }
  private Object reference(String name, Object[] a, Object o, long at, int k) {
    if (a.length == k) return Cells.getObject(o, at);
    Object x = type.cast(a[k]);
    if (name.startsWith("set")) { Cells.putObject(o, at, x); return null; }
    if (name.startsWith("getAndSet")) return Cells.swapObject(o, at, x);
    Object y = type.cast(a[k + 1]);
    if (name.contains("ompareAndSet")) return Cells.casObject(o, at, x, y);
    Object v; do if ((v = Cells.getObject(o, at)) != x) return v; while (!Cells.casObject(o, at, x, y)); return x;
  }
}
