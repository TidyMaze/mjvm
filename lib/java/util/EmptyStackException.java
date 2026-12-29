package java.util;
public class EmptyStackException extends RuntimeException {
  public EmptyStackException() {}
  public EmptyStackException(String m) { super(m); }
  public EmptyStackException(String m, Throwable c) { super(m); initCause(c); }
  public EmptyStackException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
