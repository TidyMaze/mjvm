package java.lang;
public class LinkageError extends Error {
  public LinkageError() {}
  public LinkageError(String m) { super(m); }
  public LinkageError(String m, Throwable c) { super(m); initCause(c); }
  public LinkageError(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
