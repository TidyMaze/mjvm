package java.lang.ref;
/** References are strong here: the collector never clears them. */
public abstract class Reference<T> { private T t; private final ReferenceQueue<? super T> q; Reference(T t, ReferenceQueue<? super T> q) { this.t = t; this.q = q; } public T get() { return t; } public void clear() { t = null; } public final boolean refersTo(T o) { return t == o; } public boolean enqueue() { clear(); return false; } public boolean isEnqueued() { return false; } }
