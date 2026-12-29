package java.lang;
public class InternalError extends VirtualMachineError {
  public InternalError() {}
  public InternalError(String m) { super(m); }
  public InternalError(String m, Throwable c) { super(m); initCause(c); }
  public InternalError(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
