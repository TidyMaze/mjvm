package java.lang;
import java.lang.annotation.Annotation; import java.lang.reflect.*; import java.util.*;
public final class Class<T> implements Type, GenericDeclaration, AnnotatedElement, java.io.Serializable {
  long ptr;
  /** ClassFile of this class, once needed. */
  public Object reflection;
  /** Last ClassValue asked for this class, and its value. */
  ClassValue<?> valueKey; Object value;
  public native String getName(); public native String getSimpleName(); public native boolean isInstance(Object o);
  public native Class<? super T> getSuperclass(); public native boolean isInterface(); public native boolean isArray(); public native Class<?> getComponentType(); public Class<?> componentType() { return getComponentType(); }
  public T[] getEnumConstants() { if (!isEnum()) return null; if (!initialized0()) java.lang.reflect.Accessor.initialize(this); return values0(); } private native T[] values0(); public static native Object newArray(Class<?> c, int n);
  // Used by java.lang.reflect
  static native byte[] res0(String n); private native byte[] bytes0(); private native int flags0(); private native Class<?>[] interfaces0();
  public static native Class<?> load0(String n); public static native Class<?> primitive0(int t); public native int primitive1(); public native boolean initialized0(); public static native Class<?> define0(byte[] b); public native Object allocate0();
  public byte[] classBytes() { return bytes0(); } public int rawFlags() { return flags0() & ~32; }

  public static Class<?> forName(String n) throws ClassNotFoundException { return forName(n, true, null); }
  public static Class<?> forName(String n, boolean init, ClassLoader l) throws ClassNotFoundException { if (n.isEmpty() || n.indexOf('/') >= 0) throw new ClassNotFoundException(n); Class<?> c; try { c = load0(n.replace('.', '/')); } catch (NoClassDefFoundError e) { if (!n.replace('.', '/').equals(e.getMessage())) throw e; if (l != null && l != ClassLoader.getSystemClassLoader()) return l.findClass(n); throw new ClassNotFoundException(n); } if (init) Accessor.initialize(c); return c; }
  private String resource(String n) { if (n.startsWith("/")) return n.substring(1); String c = getName(); int i = c.lastIndexOf('.'); return i < 0 ? n : c.substring(0, i + 1).replace('.', '/') + n; }
  public java.io.InputStream getResourceAsStream(String n) { byte[] b = res0(resource(n)); return b == null ? null : new java.io.ByteArrayInputStream(b); } public java.net.URL getResource(String n) { return ClassLoader.getSystemResource(resource(n)); }
  public ClassLoader getClassLoader() { String n = getName(); return isPrimitive() || n.startsWith("java.") || n.startsWith("[") ? null : ClassLoader.getSystemClassLoader(); } public java.security.ProtectionDomain getProtectionDomain() { return new java.security.ProtectionDomain(null, null); }

  public String getTypeName() { return isArray() ? getComponentType().getTypeName() + "[]" : getName(); }
  public String getPackageName() { String n = isArray() ? getComponentType().getPackageName() : getName(); int i = n.lastIndexOf('.'); return isPrimitive() ? "java.lang" : i < 0 ? "" : n.substring(0, i); } public Package getPackage() { return isArray() || isPrimitive() ? null : new Package(getPackageName()); }
  public String getCanonicalName() { if (isArray()) { String c = getComponentType().getCanonicalName(); return c == null ? null : c + "[]"; } if (isLocalClass() || isAnonymousClass()) return null; Class<?> d = getDeclaringClass(); return d == null ? getName() : d.getCanonicalName() == null ? null : d.getCanonicalName() + "." + getSimpleName(); }
  public boolean desiredAssertionStatus() { return false; } public boolean isPrimitive() { return primitive1() != 0; } public Class<?> arrayType() { return newArray(this, 0).getClass(); } public String descriptorString() { return isPrimitive() ? "" + (char) primitive1() : isArray() ? "[" + getComponentType().descriptorString() : "L" + getName().replace('.', '/') + ";"; }
  public T cast(Object o) { if (o != null && !isInstance(o)) throw new ClassCastException("Cannot cast " + o.getClass().getName() + " to " + getName()); return (T) o; } public <U> Class<? extends U> asSubclass(Class<U> c) { if (c.isAssignableFrom(this)) return (Class<? extends U>) this; throw new ClassCastException(toString()); }
  public String toString() { return (isPrimitive() ? "" : isInterface() ? "interface " : "class ") + getName(); }
  public Class<?>[] getInterfaces() { return isArray() ? new Class<?>[] { Cloneable.class, java.io.Serializable.class } : interfaces0(); }
  public boolean isAssignableFrom(Class<?> c) { if (this == c) return true; if (isPrimitive() || c.isPrimitive()) return false; if (this == (Class<?>) Object.class) return true; if (c.isArray()) return isArray() ? getComponentType().isAssignableFrom(c.getComponentType()) : this == (Class<?>) Cloneable.class || this == (Class<?>) java.io.Serializable.class; for (Class<?> k = c; k != null; k = k.getSuperclass()) { if (k == this) return true; if (isInterface()) for (Class<?> i : k.interfaces0()) if (isAssignableFrom(i)) return true; } return false; }

  public int getModifiers() { return isArray() ? 0x410 | getComponentType().getModifiers() & 7 : isPrimitive() ? 0x411 : ClassFile.of(this).flags & 0x7E1F; }
  public boolean isEnum() { return getSuperclass() == (Class<?>) Enum.class; } public boolean isRecord() { return getSuperclass() == (Class<?>) Record.class; } public boolean isAnnotation() { return (flags0() & 0x2000) != 0; } public boolean isSynthetic() { return (flags0() & 0x1000) != 0; } public boolean isHidden() { return getName().contains("$$Lambda"); } public boolean isSealed() { return ClassFile.of(this).permitted != null; }
  private static Class<?> named(String n) { return n == null ? null : load0(n); }
  public Class<?>[] getPermittedSubclasses() { String[] p = ClassFile.of(this).permitted; if (p == null) return null; Class<?>[] r = new Class<?>[p.length]; for (int i = 0; i < r.length; i++) r[i] = load0(p[i]); return r; }
  public boolean isAnonymousClass() { return ClassFile.of(this).anonymous; } public boolean isLocalClass() { ClassFile f = ClassFile.of(this); return f.inner && !f.anonymous && f.outer == null; } public boolean isMemberClass() { return ClassFile.of(this).outer != null; }
  public Class<?> getDeclaringClass() { return named(ClassFile.of(this).outer); } public Class<?> getEnclosingClass() { ClassFile f = ClassFile.of(this); return named(f.enclosing != null ? f.enclosing : f.outer); } public Method getEnclosingMethod() { return null; } public Constructor<?> getEnclosingConstructor() { return null; }
  public Class<?>[] getDeclaredClasses() { List<String> l = ClassFile.memberClasses(this); Class<?>[] r = new Class<?>[l.size()]; for (int i = 0; i < r.length; i++) r[i] = load0(l.get(i)); return r; } public Class<?>[] getClasses() { List<Class<?>> l = new ArrayList<>(); for (Class<?> c = this; c != null; c = c.getSuperclass()) for (Class<?> k : c.getDeclaredClasses()) if (java.lang.reflect.Modifier.isPublic(k.getModifiers())) l.add(k); return l.toArray(new Class<?>[0]); }

  public Field[] getDeclaredFields() { return ClassFile.declaredFields(this); } public Method[] getDeclaredMethods() { return ClassFile.declaredMethods(this); } public Constructor<?>[] getDeclaredConstructors() { return ClassFile.declaredConstructors(this); } public RecordComponent[] getRecordComponents() { return ClassFile.recordComponents(this); }
  public Field[] getFields() { return ClassFile.publicFields(this); } public Method[] getMethods() { return ClassFile.publicMethods(this); } public Constructor<?>[] getConstructors() { List<Constructor<?>> l = new ArrayList<>(); for (Constructor<?> c : getDeclaredConstructors()) if (java.lang.reflect.Modifier.isPublic(c.getModifiers())) l.add(c); return l.toArray(new Constructor<?>[0]); }
  private String signature(String n, Class<?>[] p) { StringBuilder b = new StringBuilder(getName() + "." + n + "("); String s = ""; if (p != null) for (Class<?> c : p) { b.append(s).append(c == null ? "null" : c.getName()); s = ", "; } return b.append(')').toString(); }
  private <M extends Executable> M found(M m, String n, Class<?>[] p) throws NoSuchMethodException { if (m == null) throw new NoSuchMethodException(signature(n, p)); return m; }
  public Method getMethod(String n, Class<?>... p) throws NoSuchMethodException { return found(ClassFile.find(getMethods(), n, p), n, p); } public Method getDeclaredMethod(String n, Class<?>... p) throws NoSuchMethodException { return found(ClassFile.find(getDeclaredMethods(), n, p), n, p); }
  public Constructor<T> getConstructor(Class<?>... p) throws NoSuchMethodException { return (Constructor<T>) found(ClassFile.find(getConstructors(), null, p), "<init>", p); } public Constructor<T> getDeclaredConstructor(Class<?>... p) throws NoSuchMethodException { return (Constructor<T>) found(ClassFile.find(getDeclaredConstructors(), null, p), "<init>", p); }
  public Field getField(String n) throws NoSuchFieldException { for (Field f : getFields()) if (f.getName().equals(n)) return f; throw new NoSuchFieldException(n); } public Field getDeclaredField(String n) throws NoSuchFieldException { for (Field f : getDeclaredFields()) if (f.getName().equals(n)) return f; throw new NoSuchFieldException(n); }
  public T newInstance() throws InstantiationException, IllegalAccessException { try { return getDeclaredConstructor().newInstance(); } catch (NoSuchMethodException e) { throw new InstantiationException(getName()); } catch (InvocationTargetException e) { Class.<RuntimeException>sneaky(e.getCause()); return null; } } private static <X extends Throwable> void sneaky(Throwable t) throws X { throw (X) t; }

  public TypeVariable<Class<T>>[] getTypeParameters() { return (TypeVariable<Class<T>>[]) (Object) Signature.variables(this); }
  public Type getGenericSuperclass() { Type[] t = isInterface() ? null : Signature.supers(this); return t == null ? getSuperclass() : t[0]; }
  public Type[] getGenericInterfaces() { Type[] t = Signature.supers(this); return t == null ? getInterfaces() : Arrays.copyOfRange(t, 1, t.length); }
  public Annotation[] getAnnotations() { return ClassFile.annotations(this, true); } public Annotation[] getDeclaredAnnotations() { return ClassFile.annotations(this, false); }
}
