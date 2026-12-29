package java.util.concurrent;
public class BrokenBarrierException extends Exception {
  public BrokenBarrierException() {}
  public BrokenBarrierException(String m) { super(m); }
  public BrokenBarrierException(String m, Throwable c) { super(m); initCause(c); }
  public BrokenBarrierException(Throwable c) { super(c == null ? null : c.toString()); initCause(c); }
}
