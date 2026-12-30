package java.lang.ref;
public class SoftReference<T> extends Reference<T> { public SoftReference(T t) { super(t, null); } public SoftReference(T t, ReferenceQueue<? super T> q) { super(t, q); } }
