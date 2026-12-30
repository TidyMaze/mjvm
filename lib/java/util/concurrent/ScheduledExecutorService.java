package java.util.concurrent;
public interface ScheduledExecutorService extends ExecutorService { ScheduledFuture<?> schedule(Runnable r, long d, TimeUnit u); <V> ScheduledFuture<V> schedule(Callable<V> r, long d, TimeUnit u); ScheduledFuture<?> scheduleAtFixedRate(Runnable r, long i, long p, TimeUnit u); ScheduledFuture<?> scheduleWithFixedDelay(Runnable r, long i, long p, TimeUnit u); }
