package java.util.concurrent;
public class ExecutionException extends Exception {
  public ExecutionException() {}
  public ExecutionException(String m) { super(m); }
  public ExecutionException(String m, Throwable c) { super(m); initCause(c); }
  public ExecutionException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
