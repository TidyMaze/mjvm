package java.util.concurrent.atomic;
import java.lang.reflect.*;
/** What the field updaters share. */
final class Updaters { private Updaters() {} static long offset(Class<?> c, String n, Class<?> t) { try { Field f = c.getDeclaredField(n); if (t == null ? f.getType().isPrimitive() : f.getType() != t) throw new IllegalArgumentException("Must be " + (t == null ? "reference" : t.getName()) + " type"); if (!Modifier.isVolatile(f.getModifiers())) throw new IllegalArgumentException("Must be volatile type"); return Cells.offset(f); } catch (NoSuchFieldException e) { throw new RuntimeException(e); } } static Object check(Class<?> c, Object o) { if (!c.isInstance(o)) throw new ClassCastException(); return o; } }
