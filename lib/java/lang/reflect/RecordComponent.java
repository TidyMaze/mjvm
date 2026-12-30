package java.lang.reflect;
import java.lang.annotation.Annotation;
public final class RecordComponent implements AnnotatedElement { private final Class<?> cls; private final ClassFile.Info info; RecordComponent(Class<?> c, ClassFile.Info i) { cls = c; info = i; }
  public String getName() { return info.name; } public Class<?> getType() { return ClassFile.type(info.desc); } public Type getGenericType() { return info.sig == null ? getType() : Signature.field(info.sig, cls); } public String getGenericSignature() { return info.sig; } public Class<?> getDeclaringRecord() { return cls; } public Method getAccessor() { return ClassFile.find(ClassFile.of(cls).methods(), info.name, null); }
  public Annotation[] getAnnotations() { return AnnotationParser.parse(ClassFile.of(cls), info.ann); } public Annotation[] getDeclaredAnnotations() { return getAnnotations(); } public String toString() { return getType().getTypeName() + " " + getName(); } }
