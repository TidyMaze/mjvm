package java.lang;
public class StringIndexOutOfBoundsException extends IndexOutOfBoundsException {
  public StringIndexOutOfBoundsException() {}
  public StringIndexOutOfBoundsException(String m) { super(m); }
  public StringIndexOutOfBoundsException(String m, Throwable c) { super(m); initCause(c); }
  public StringIndexOutOfBoundsException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
  public StringIndexOutOfBoundsException(int i) { this("String index out of range: " + i); }
}
