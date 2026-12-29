package java.util.concurrent;
public class CancellationException extends IllegalStateException {
  public CancellationException() {}
  public CancellationException(String m) { super(m); }
  public CancellationException(String m, Throwable c) { super(m); initCause(c); }
  public CancellationException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
