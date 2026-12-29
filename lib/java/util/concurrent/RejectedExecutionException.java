package java.util.concurrent;
public class RejectedExecutionException extends RuntimeException {
  public RejectedExecutionException() {}
  public RejectedExecutionException(String m) { super(m); }
  public RejectedExecutionException(String m, Throwable c) { super(m); initCause(c); }
  public RejectedExecutionException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
