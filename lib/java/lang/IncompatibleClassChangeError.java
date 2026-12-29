package java.lang;
public class IncompatibleClassChangeError extends LinkageError {
  public IncompatibleClassChangeError() {}
  public IncompatibleClassChangeError(String m) { super(m); }
  public IncompatibleClassChangeError(String m, Throwable c) { super(m); initCause(c); }
  public IncompatibleClassChangeError(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
