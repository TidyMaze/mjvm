package java.lang;
public class IllegalStateException extends RuntimeException {
  public IllegalStateException() {}
  public IllegalStateException(String m) { super(m); }
  public IllegalStateException(String m, Throwable c) { super(m); initCause(c); }
  public IllegalStateException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
