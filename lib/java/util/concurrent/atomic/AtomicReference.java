package java.util.concurrent.atomic;
import java.util.function.*;
public class AtomicReference<V> { private volatile V v; public AtomicReference() {} public AtomicReference(V x) { v = x; } public final V get() { return v; } public final void set(V x) { v = x; } public final synchronized boolean compareAndSet(V a, V b) { if (v != a) return false; v = b; return true; } public final synchronized V getAndSet(V x) { V o = v; v = x; return o; } public final V updateAndGet(UnaryOperator<V> f) { V o, n; do { o = v; n = f.apply(o); } while (!compareAndSet(o, n)); return n; } public final V getAndUpdate(UnaryOperator<V> f) { V o; do o = v; while (!compareAndSet(o, f.apply(o))); return o; } public String toString() { return String.valueOf(v); }
  public final void lazySet(V x) { v = x; } public final boolean weakCompareAndSet(V a, V b) { return compareAndSet(a, b); } public final V getAcquire() { return v; } public final void setRelease(V x) { v = x; } public final V getPlain() { return v; }
}
