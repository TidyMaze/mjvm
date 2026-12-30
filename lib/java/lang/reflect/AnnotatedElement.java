package java.lang.reflect;
import java.lang.annotation.*; import java.util.*;
public interface AnnotatedElement {
  Annotation[] getAnnotations(); Annotation[] getDeclaredAnnotations();
  default <A extends Annotation> A getAnnotation(Class<A> c) { for (Annotation a : getAnnotations()) if (a.annotationType() == c) return (A) a; return null; }
  default <A extends Annotation> A getDeclaredAnnotation(Class<A> c) { for (Annotation a : getDeclaredAnnotations()) if (a.annotationType() == c) return (A) a; return null; }
  default boolean isAnnotationPresent(Class<? extends Annotation> c) { return getAnnotation(c) != null; }
  default <A extends Annotation> A[] getAnnotationsByType(Class<A> c) { return AnnotationParser.byType(getAnnotations(), c); }
  default <A extends Annotation> A[] getDeclaredAnnotationsByType(Class<A> c) { return AnnotationParser.byType(getDeclaredAnnotations(), c); }
}
