package java.lang.reflect;
public final class Constructor<T> extends Executable {
  Constructor(Class<?> c, ClassFile.Info i) { super(c, i); } public String getName() { return cls.getName(); } public Class<T> getDeclaringClass() { return (Class<T>) cls; }
  public T newInstance(Object... a) throws InstantiationException, IllegalAccessException, InvocationTargetException { if (Modifier.isAbstract(cls.getModifiers())) throw new InstantiationException(); if (cls.isEnum()) throw new IllegalArgumentException("Cannot reflectively create enum objects"); a = Accessor.convert(a, params()); if (call == null) call = Accessor.method(cls, info); try { return (T) call.$call(null, a); } catch (Throwable t) { throw new InvocationTargetException(t); } }
  public boolean equals(Object o) { return o instanceof Constructor<?> m && m.cls == cls && m.info.desc.equals(info.desc); } public String toString() { return mods() + cls.getTypeName() + list(); }
}
