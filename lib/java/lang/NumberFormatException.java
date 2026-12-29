package java.lang;
public class NumberFormatException extends IllegalArgumentException {
  public NumberFormatException() {}
  public NumberFormatException(String m) { super(m); }
  public NumberFormatException(String m, Throwable c) { super(m); initCause(c); }
  public NumberFormatException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
