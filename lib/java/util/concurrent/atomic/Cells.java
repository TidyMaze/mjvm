package java.util.concurrent.atomic;
/**
 * Atomic accesses to the memory of a field or array element, `at` bytes after the start of an object.
 * Negative: the opposite of the address of a static field. `size` is in bytes; values are sign extended.
 */
public final class Cells {
  private Cells() {}
  /** Where the elements of any array start. */
  public static final long ELEMENTS = elements0();
  private static native long elements0();
  private static native long offset0(Class<?> c, String field);

  public static native long get(Object o, long at, int size);
  public static native void put(Object o, long at, int size, long v);
  public static native boolean cas(Object o, long at, int size, long expected, long v);
  public static native Object getObject(Object o, long at);
  public static native void putObject(Object o, long at, Object v);
  public static native boolean casObject(Object o, long at, Object expected, Object v);
  public static native Object swapObject(Object o, long at, Object v);
  /** Orders everything before with everything after. */
  public static native void fence();

  public static long add(Object o, long at, int size, long d) { long v; do v = get(o, at, size); while (!cas(o, at, size, v, v + d)); return v; }
  public static long swap(Object o, long at, int size, long x) { long v; do v = get(o, at, size); while (!cas(o, at, size, v, x)); return v; }
  /** Offset of a field, whose class is initialized if the field is static. */
  public static long offset(java.lang.reflect.Field f) {
    Class<?> c = f.getDeclaringClass();
    if (java.lang.reflect.Modifier.isStatic(f.getModifiers())) try { Class.forName(c.getName()); } catch (ClassNotFoundException e) {}
    return offset0(c, f.getName());
  }
  /** Bytes of a value of this type, or 0 for a reference. */
  public static int size(Class<?> t) { return t == long.class || t == double.class ? 8 : t == int.class || t == float.class ? 4 : t == short.class || t == char.class ? 2 : t == byte.class || t == boolean.class ? 1 : 0; }
  public static int scale(Class<?> element) { int n = size(element); return n == 0 ? reference0() : n; }
  private static native int reference0();
  static long at(int i, int length, int scale) { if (i < 0 || i >= length) throw new IndexOutOfBoundsException("index " + i); return ELEMENTS + (long) i * scale; }
}
