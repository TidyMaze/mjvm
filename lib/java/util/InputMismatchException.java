package java.util;
public class InputMismatchException extends NoSuchElementException {
  public InputMismatchException() {}
  public InputMismatchException(String m) { super(m); }
  public InputMismatchException(String m, Throwable c) { super(m); initCause(c); }
  public InputMismatchException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
