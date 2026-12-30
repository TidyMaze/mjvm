package java.lang;
public class ArrayIndexOutOfBoundsException extends IndexOutOfBoundsException {
  public ArrayIndexOutOfBoundsException() {}
  public ArrayIndexOutOfBoundsException(String m) { super(m); }
  public ArrayIndexOutOfBoundsException(String m, Throwable c) { super(m); initCause(c); }
  public ArrayIndexOutOfBoundsException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
  public ArrayIndexOutOfBoundsException(int i) { this("Array index out of range: " + i); }
}
