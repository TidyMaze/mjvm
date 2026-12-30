package java.lang.reflect;
public class InvocationTargetException extends ReflectiveOperationException { public InvocationTargetException(Throwable t) { super(null, t); } public InvocationTargetException(Throwable t, String m) { super(m, t); } public Throwable getTargetException() { return getCause(); } }
