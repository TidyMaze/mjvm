package java.util;
public class NoSuchElementException extends RuntimeException {
  public NoSuchElementException() {}
  public NoSuchElementException(String m) { super(m); }
  public NoSuchElementException(String m, Throwable c) { super(m); initCause(c); }
  public NoSuchElementException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
