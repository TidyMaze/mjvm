package java.util.concurrent;
public class TimeoutException extends Exception {
  public TimeoutException() {}
  public TimeoutException(String m) { super(m); }
  public TimeoutException(String m, Throwable c) { super(m); initCause(c); }
  public TimeoutException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
