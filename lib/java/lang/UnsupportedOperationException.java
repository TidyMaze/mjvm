package java.lang;
public class UnsupportedOperationException extends RuntimeException {
  public UnsupportedOperationException() {}
  public UnsupportedOperationException(String m) { super(m); }
  public UnsupportedOperationException(String m, Throwable c) { super(m); initCause(c); }
  public UnsupportedOperationException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
