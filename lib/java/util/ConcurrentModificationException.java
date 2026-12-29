package java.util;
public class ConcurrentModificationException extends RuntimeException {
  public ConcurrentModificationException() {}
  public ConcurrentModificationException(String m) { super(m); }
  public ConcurrentModificationException(String m, Throwable c) { super(m); initCause(c); }
  public ConcurrentModificationException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
