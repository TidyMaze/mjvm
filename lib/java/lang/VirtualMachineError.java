package java.lang;
public class VirtualMachineError extends Error {
  public VirtualMachineError() {}
  public VirtualMachineError(String m) { super(m); }
  public VirtualMachineError(String m, Throwable c) { super(m); initCause(c); }
  public VirtualMachineError(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
