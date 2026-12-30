package java.lang.reflect;
import java.util.*;
/** Reads what the VM does not keep from a class file: member lists with their generic signatures and annotations. */
public final class ClassFile {
  static final class Info { int flags; String name, desc, sig; byte[] ann; List<byte[]> parAnn; String[] exc = {}; int def = -1; byte[] defBytes; String[] parNames; }
  final byte[] b; private int p; final int[] at; final Class<?> cls;
  public int flags; public String sig, outer, enclosing, innerName; public boolean inner, anonymous; byte[] ann; Info[] fields, methods, components; public String[] permitted; List<String> members = new ArrayList<>();
  Field[] fieldObjects; Method[] methodObjects; Constructor<?>[] constructorObjects; Annotation0 annotations;
  static final class Annotation0 { java.lang.annotation.Annotation[] own, all; }

  public static ClassFile of(Class<?> c) { ClassFile f = (ClassFile) c.reflection; if (f == null) c.reflection = f = new ClassFile(c); return f; }
  int u1() { return b[p++] & 255; } int u2() { return u1() << 8 | u1(); } int u4() { return u2() << 16 | u2(); }
  int u2(int i) { return (b[i] & 255) << 8 | b[i + 1] & 255; } int i4(int i) { return u2(i) << 16 | u2(i + 2); }
  String utf(int i) { return i == 0 ? null : new String(b, at[i] + 2, u2(at[i])); }
  String cls(int i) { return i == 0 ? null : utf(u2(at[i])); }
  private ClassFile(Class<?> c) {
    cls = c; b = c.isArray() || c.isPrimitive() ? null : c.classBytes(); fields = methods = new Info[0];
    if (b == null) { flags = c.isPrimitive() || c.isArray() ? 0x411 : c.rawFlags(); at = null; return; }
    p = 8; int n = u2(); at = new int[n];
    for (int i = 1; i < n; i++) { int t = u1(); at[i] = p; switch (t) { case 1 -> { int l = u2(); p += l; } case 5, 6 -> { p += 8; i++; } case 7, 8, 16, 19, 20 -> p += 2; case 15 -> p += 3; default -> p += 4; } }
    flags = u2() & ~32; String me = cls(u2()); u2(); int k = u2(); p += 2 * k; fields = members(); methods = members();
    for (int a = u2(); a > 0; a--) { String s = utf(u2()); int e = u4() + p; switch (s) {
      case "Signature" -> sig = utf(u2()); case "RuntimeVisibleAnnotations" -> ann = Arrays.copyOfRange(b, p, e);
      case "EnclosingMethod" -> enclosing = cls(u2());
      case "InnerClasses" -> { for (int j = u2(); j > 0; j--) { String in = cls(u2()), out = cls(u2()), nm = utf(u2()); int f = u2(); if (me.equals(in)) { inner = true; outer = out; innerName = nm; anonymous = nm == null; flags = f; } else if (me.equals(out)) members.add(in); } }
      case "PermittedSubclasses" -> { permitted = new String[u2()]; for (int j = 0; j < permitted.length; j++) permitted[j] = cls(u2()); }
      case "Record" -> { components = new Info[u2()]; for (int j = 0; j < components.length; j++) { Info f = new Info(); f.name = utf(u2()); f.desc = utf(u2()); attributes(f); components[j] = f; } }
      default -> {} } p = e; }
  }
  private Info[] members() { Info[] r = new Info[u2()]; for (int i = 0; i < r.length; i++) { Info f = r[i] = new Info(); f.flags = u2(); f.name = utf(u2()); f.desc = utf(u2()); attributes(f); } return r; }
  private void attributes(Info f) { for (int a = u2(); a > 0; a--) { String s = utf(u2()); int e = u4() + p; switch (s) {
      case "Signature" -> f.sig = utf(u2()); case "RuntimeVisibleAnnotations" -> f.ann = Arrays.copyOfRange(b, p, e); case "AnnotationDefault" -> f.defBytes = Arrays.copyOfRange(b, p, e);
      case "RuntimeVisibleParameterAnnotations" -> { f.parAnn = new ArrayList<>(); int n = u1(); for (int i = 0; i < n; i++) { int s0 = p; for (int k = u2(); k > 0; k--) { u2(); skipPairs(); } f.parAnn.add(Arrays.copyOfRange(b, s0, p)); } }
      case "Exceptions" -> { f.exc = new String[u2()]; for (int i = 0; i < f.exc.length; i++) f.exc[i] = cls(u2()); }
      case "MethodParameters" -> { f.parNames = new String[u1()]; for (int i = 0; i < f.parNames.length; i++) { f.parNames[i] = utf(u2()); u2(); } }
      default -> {} } p = e; } }
  private void skipPairs() { for (int k = u2(); k > 0; k--) { u2(); skipValue(); } }
  private void skipValue() { switch (u1()) { case 'e' -> p += 4; case '@' -> { u2(); skipPairs(); } case '[' -> { for (int k = u2(); k > 0; k--) skipValue(); } default -> p += 2; } }

  /** Class of a descriptor. */
  static Class<?> type(String d) { return d.length() == 1 ? Class.primitive0(d.charAt(0)) : Class.load0(d.charAt(0) == 'L' ? d.substring(1, d.length() - 1) : d); }
  static Class<?>[] parameters(String d) { List<Class<?>> l = new ArrayList<>(); int i = 1; while (d.charAt(i) != ')') { int j = i; while (d.charAt(j) == '[') j++; j = d.charAt(j) == 'L' ? d.indexOf(';', j) + 1 : j + 1; l.add(type(d.substring(i, j))); i = j; } return l.toArray(new Class<?>[0]); }
  static Class<?> result(String d) { return type(d.substring(d.indexOf(')') + 1)); }
  static String descriptor(Class<?> c) { int p = c.primitive1(); return p != 0 ? "" + (char) p : c.isArray() ? c.getName().replace('.', '/') : "L" + c.getName().replace('.', '/') + ";"; }

  Field[] fields() { if (fieldObjects == null) { Field[] r = new Field[fields.length]; for (int i = 0; i < r.length; i++) r[i] = new Field(cls, fields[i]); fieldObjects = r; } return fieldObjects; }
  Method[] methods() { if (methodObjects == null) { List<Method> l = new ArrayList<>(); for (Info i : methods) if (i.name.charAt(0) != '<') l.add(new Method(cls, i)); methodObjects = l.toArray(new Method[0]); } return methodObjects; }
  Constructor<?>[] constructors() { if (constructorObjects == null) { List<Constructor<?>> l = new ArrayList<>(); for (Info i : methods) if (i.name.equals("<init>")) l.add(new Constructor<>(cls, i)); constructorObjects = l.toArray(new Constructor<?>[0]); } return constructorObjects; }

  // ---- For java.lang.Class
  public static Field[] declaredFields(Class<?> c) { return of(c).fields().clone(); } public static Method[] declaredMethods(Class<?> c) { return of(c).methods().clone(); } public static Constructor<?>[] declaredConstructors(Class<?> c) { return of(c).constructors().clone(); }
  public static List<String> memberClasses(Class<?> c) { return of(c).members; }
  public static Field[] publicFields(Class<?> c) { List<Field> l = new ArrayList<>(); for (Field f : of(c).fields()) if (Modifier.isPublic(f.getModifiers())) l.add(f); for (Class<?> i : c.getInterfaces()) for (Field f : publicFields(i)) if (!l.contains(f)) l.add(f); if (c.getSuperclass() != null) for (Field f : publicFields(c.getSuperclass())) if (!l.contains(f)) l.add(f); return l.toArray(new Field[0]); }
  private static String key(Method m) { return m.getName() + m.info.desc; }
  public static Method[] publicMethods(Class<?> c) { Map<String, Method> l = new LinkedHashMap<>(); for (Method m : of(c).methods()) if (Modifier.isPublic(m.getModifiers())) l.put(key(m), m); Class<?> s = c.isArray() ? Object.class : c.getSuperclass(); if (s != null) for (Method m : publicMethods(s)) l.putIfAbsent(key(m), m);
    for (Class<?> i : c.getInterfaces()) for (Method m : publicMethods(i)) if (!Modifier.isStatic(m.getModifiers())) { Method o = l.get(key(m)); if (o == null || o.getDeclaringClass().isInterface() && Modifier.isAbstract(o.getModifiers()) && o.getDeclaringClass().isAssignableFrom(m.getDeclaringClass())) l.put(key(m), m); } return l.values().toArray(new Method[0]); }
  public static <M extends Executable> M find(M[] all, String n, Class<?>[] p) { M best = null; for (M m : all) if ((n == null || m.getName().equals(n)) && Arrays.equals(m.getParameterTypes(), p == null ? new Class<?>[0] : p)) if (best == null || m instanceof Method x && ((Method) (Object) best).getReturnType() != x.getReturnType() && ((Method) (Object) best).getReturnType().isAssignableFrom(x.getReturnType())) best = m; return best; }
  public static RecordComponent[] recordComponents(Class<?> c) { ClassFile f = of(c); if (f.components == null) return null; RecordComponent[] r = new RecordComponent[f.components.length]; for (int i = 0; i < r.length; i++) r[i] = new RecordComponent(c, f.components[i]); return r; }
  public static java.lang.annotation.Annotation[] annotations(Class<?> c, boolean inherited) { ClassFile f = of(c); if (f.annotations == null) { Annotation0 a = new Annotation0(); a.own = AnnotationParser.parse(f, f.ann); List<java.lang.annotation.Annotation> l = new ArrayList<>(Arrays.asList(a.own)); if (c.getSuperclass() != null) o: for (java.lang.annotation.Annotation x : annotations(c.getSuperclass(), true)) { if (!x.annotationType().isAnnotationPresent(java.lang.annotation.Inherited.class)) continue; for (java.lang.annotation.Annotation y : a.own) if (y.annotationType() == x.annotationType()) continue o; l.add(x); } a.all = l.toArray(new java.lang.annotation.Annotation[0]); f.annotations = a; } return (inherited ? f.annotations.all : f.annotations.own).clone(); }
}
