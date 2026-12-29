package java.lang;
public class SecurityException extends RuntimeException {
  public SecurityException() {}
  public SecurityException(String m) { super(m); }
  public SecurityException(String m, Throwable c) { super(m); initCause(c); }
  public SecurityException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
