package java.util.concurrent;
public interface Future<V> { V get() throws InterruptedException, ExecutionException; V get(long t, TimeUnit u) throws InterruptedException, ExecutionException, TimeoutException; boolean isDone(); default boolean cancel(boolean b) { return false; } default boolean isCancelled() { return false; } }
