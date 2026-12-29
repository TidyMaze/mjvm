package java.util;
public class IllegalFormatException extends IllegalArgumentException {
  public IllegalFormatException() {}
  public IllegalFormatException(String m) { super(m); }
  public IllegalFormatException(String m, Throwable c) { super(m); initCause(c); }
  public IllegalFormatException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
