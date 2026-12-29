package java.util.concurrent;
public class CompletionException extends RuntimeException {
  public CompletionException() {}
  public CompletionException(String m) { super(m); }
  public CompletionException(String m, Throwable c) { super(m); initCause(c); }
  public CompletionException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
