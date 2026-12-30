package java.lang.reflect;
import java.lang.annotation.Annotation;
/** Access checks are not enforced by this VM. */
public class AccessibleObject implements AnnotatedElement {
  boolean accessible; protected AccessibleObject() {} public void setAccessible(boolean b) { accessible = b; } public static void setAccessible(AccessibleObject[] a, boolean b) { for (AccessibleObject o : a) o.setAccessible(b); } public final boolean trySetAccessible() { accessible = true; return true; } public boolean isAccessible() { return accessible; } public final boolean canAccess(Object o) { return true; }
  public Annotation[] getAnnotations() { return getDeclaredAnnotations(); } public Annotation[] getDeclaredAnnotations() { return new Annotation[0]; }
}
