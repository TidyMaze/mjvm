package java.util.concurrent.atomic;
public class AtomicReferenceArray<E> { private final Object[] a; public AtomicReferenceArray(int n) { a = new Object[n]; } public AtomicReferenceArray(E[] x) { a = java.util.Arrays.copyOf(x, x.length, Object[].class); } public final int length() { return a.length; } public final synchronized E get(int i) { return (E) a[i]; } public final synchronized void set(int i, E v) { a[i] = v; } public final synchronized E getAndSet(int i, E v) { E o = (E) a[i]; a[i] = v; return o; } public final synchronized boolean compareAndSet(int i, E e, E v) { if (a[i] != e) return false; a[i] = v; return true; } public synchronized String toString() { return java.util.Arrays.toString(a); }
  public final void lazySet(int i, E v) { set(i, v); }
}
