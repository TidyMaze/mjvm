package java.io;
public class UncheckedIOException extends RuntimeException {
  public UncheckedIOException(IOException e) { this((Throwable) e); }
  public UncheckedIOException(String m, IOException e) { this(m, (Throwable) e); }
  public UncheckedIOException() {}
  public UncheckedIOException(String m) { super(m); }
  public UncheckedIOException(String m, Throwable c) { super(m); initCause(c); }
  public UncheckedIOException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
  public IOException getCause() { return (IOException) super.getCause(); }
}
