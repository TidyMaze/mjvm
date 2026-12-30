package java.util.concurrent.atomic;
public class AtomicBoolean { private volatile boolean v; public AtomicBoolean() {} public AtomicBoolean(boolean x) { v = x; } public final boolean get() { return v; } public final void set(boolean x) { v = x; } public final synchronized boolean compareAndSet(boolean a, boolean b) { if (v != a) return false; v = b; return true; } public final synchronized boolean getAndSet(boolean x) { boolean o = v; v = x; return o; } public String toString() { return String.valueOf(v); }
  public final void lazySet(boolean b) { set(b); }
}
