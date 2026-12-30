package java.lang.annotation;
public class IncompleteAnnotationException extends RuntimeException { public IncompleteAnnotationException(Class<? extends Annotation> c, String n) { super(c.getName() + " missing element " + n); } }
