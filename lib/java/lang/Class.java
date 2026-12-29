package java.lang;
public final class Class<T> {
  long ptr;
  public native String getName(); public native String getSimpleName(); public native boolean isInstance(Object o);
  public native Class<? super T> getSuperclass(); public native boolean isInterface(); public native boolean isArray(); public native Class<?> getComponentType();
  public native T[] getEnumConstants(); public static native Object newArray(Class<?> c, int n);
  private static native byte[] res0(String n); public java.io.InputStream getResourceAsStream(String n) { String c = getName(); int i = c.lastIndexOf('.'); byte[] b = res0(n.startsWith("/") ? n.substring(1) : i < 0 ? n : c.substring(0, i + 1).replace('.', '/') + n); return b == null ? null : new java.io.ByteArrayInputStream(b); }
  public String getTypeName() { return getName(); }
  public boolean desiredAssertionStatus() { return false; }
  public T cast(Object o) { if (o != null && !isInstance(o)) throw new ClassCastException("Cannot cast " + o.getClass().getName() + " to " + getName()); return (T) o; }
  public String toString() { return (isInterface() ? "interface " : "class ") + getName(); }
}
