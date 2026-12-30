package java.lang;
public class Object {
  public Object() {}
  public final native Class<?> getClass();
  public native int hashCode();
  protected native Object clone() throws CloneNotSupportedException;
  public final native void notify();
  public final native void notifyAll();
  public boolean equals(Object o) { return this == o; }
  public String toString() { return getClass().getName() + "@" + Integer.toHexString(hashCode()); }
  private native void wait0(long ms) throws InterruptedException;
  public final void wait() throws InterruptedException { wait0(0); }
  public final void wait(long ms) throws InterruptedException { wait0(ms); }
  protected void finalize() throws Throwable {}
  public final void wait(long ms, int ns) throws InterruptedException { wait0(ns > 0 ? ms + 1 : ms); }
}
