package java.lang.reflect;
public final class Method extends Executable {
  private Class<?> ret; Method(Class<?> c, ClassFile.Info i) { super(c, i); } public String getName() { return info.name; }
  public Class<?> getReturnType() { if (ret == null) ret = ClassFile.result(info.desc); return ret; } public Type getGenericReturnType() { return info.sig == null ? getReturnType() : sig().ret; }
  public Object invoke(Object o, Object... a) throws IllegalAccessException, InvocationTargetException {
    if ((info.flags & 8) == 0) { if (o == null) throw new NullPointerException("Cannot invoke \"Object.getClass()\" because \"obj\" is null"); if (!cls.isInstance(o)) throw new IllegalArgumentException("object is not an instance of declaring class"); }
    a = Accessor.convert(a, params()); if (call == null) call = Accessor.method(cls, info); try { return call.$call(o, a); } catch (Throwable t) { throw new InvocationTargetException(t); } }
  public boolean isBridge() { return (info.flags & 64) != 0; } public boolean isDefault() { return (info.flags & 0x409) == 1 && cls.isInterface(); } public Object getDefaultValue() { return info.defBytes == null ? null : AnnotationParser.value(ClassFile.of(cls), info.defBytes, getReturnType()); }
  public boolean equals(Object o) { return o instanceof Method m && m.cls == cls && m.info.name.equals(info.name) && m.info.desc.equals(info.desc); }
  public String toString() { return mods() + (isDefault() ? "default " : "") + getReturnType().getTypeName() + " " + cls.getTypeName() + "." + getName() + list(); }
}
