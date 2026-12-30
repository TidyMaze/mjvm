package java.lang.reflect;
public class UndeclaredThrowableException extends RuntimeException { public UndeclaredThrowableException(Throwable t) { super(null, t); } public UndeclaredThrowableException(Throwable t, String m) { super(m, t); } public Throwable getUndeclaredThrowable() { return getCause(); } }
