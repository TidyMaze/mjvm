package java.lang;
public class ExceptionInInitializerError extends LinkageError {
  public ExceptionInInitializerError() {}
  public ExceptionInInitializerError(String m) { super(m); }
  public ExceptionInInitializerError(String m, Throwable c) { super(m); initCause(c); }
  public ExceptionInInitializerError(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
