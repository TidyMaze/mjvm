package java.util.concurrent;
public abstract class RecursiveTask<V> extends ForkJoinTask<V> { private V v; protected abstract V compute(); public final V getRawResult() { return v; } protected final void setRawResult(V x) { v = x; } protected final boolean exec() { v = compute(); return true; } }
