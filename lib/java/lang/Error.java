package java.lang;
public class Error extends Throwable {
  public Error() {}
  public Error(String m) { super(m); }
  public Error(String m, Throwable c) { super(m); initCause(c); }
  public Error(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
