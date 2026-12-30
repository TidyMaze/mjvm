package java.util.concurrent;
import java.util.*;
/** Each worker runs the tasks that it forked, newest first, then takes the oldest ones of the others. */
public class ForkJoinPool extends AbstractExecutorService {
  public interface ForkJoinWorkerThreadFactory { ForkJoinWorkerThread newThread(ForkJoinPool p); }
  public interface ManagedBlocker { boolean block() throws InterruptedException; boolean isReleasable(); }
  public static final ForkJoinWorkerThreadFactory defaultForkJoinWorkerThreadFactory = ForkJoinWorkerThread::new;
  private static int pools;
  private static final ForkJoinPool COMMON = new ForkJoinPool(Math.max(1, Runtime.getRuntime().availableProcessors() - 1), "ForkJoinPool.commonPool-worker-");

  private final int size; private final String name; private final Thread.UncaughtExceptionHandler handler;
  /** Tasks from outside, then those of each worker. A deque is locked by itself. */
  private final ArrayDeque<ForkJoinTask<?>> outside = new ArrayDeque<>(); private volatile ForkJoinWorkerThread[] workers = {};
  private volatile int idle; private volatile boolean stop; private int live, watching;

  public ForkJoinPool() { this(Runtime.getRuntime().availableProcessors()); }
  public ForkJoinPool(int n) { this(n, "ForkJoinPool-" + number() + "-worker-"); }
  public ForkJoinPool(int n, ForkJoinWorkerThreadFactory f, Thread.UncaughtExceptionHandler h, boolean async) { this(n, "ForkJoinPool-" + number() + "-worker-", h); }
  private ForkJoinPool(int n, String name) { this(n, name, null); }
  private ForkJoinPool(int n, String name, Thread.UncaughtExceptionHandler h) { if (n <= 0) throw new IllegalArgumentException(); size = n; this.name = name; handler = h; }
  private static synchronized int number() { return ++pools; }
  public static ForkJoinPool commonPool() { return COMMON; } public static int getCommonPoolParallelism() { return COMMON.size; } public int getParallelism() { return size; } public int getPoolSize() { return workers.length; } public boolean getAsyncMode() { return false; }

  /** Leaves a task for whoever has time. */
  void push(ForkJoinTask<?> t) {
    if (stop) throw new RejectedExecutionException("Task rejected");
    ArrayDeque<ForkJoinTask<?>> q = Thread.currentThread() instanceof ForkJoinWorkerThread w && w.getPool() == this ? w.tasks : outside;
    synchronized (q) { q.addLast(t); }
    if (idle > 0 || workers.length < size) more();
  }
  private synchronized void more() {
    if (idle > 0) { if (watching > 0) notifyAll(); else notify(); return; }
    if (workers.length == size) return;
    ForkJoinWorkerThread w = new ForkJoinWorkerThread(this); w.setName(name + (workers.length + 1)); if (handler != null) w.setUncaughtExceptionHandler(handler);
    ForkJoinWorkerThread[] a = Arrays.copyOf(workers, workers.length + 1); a[a.length - 1] = w; workers = a; live++; w.start();
  }
  private static ForkJoinTask<?> take(ArrayDeque<ForkJoinTask<?>> q, boolean newest) { synchronized (q) { return newest ? q.pollLast() : q.pollFirst(); } }
  private ForkJoinTask<?> find(ForkJoinWorkerThread me) {
    ForkJoinTask<?> t = take(me.tasks, true);
    if (t == null) for (ForkJoinWorkerThread w : workers) if (w != me && (t = take(w.tasks, false)) != null) break;
    return t == null ? take(outside, false) : t;
  }
  /** Life of a worker. */
  void work(ForkJoinWorkerThread me) {
    for (;;) {
      ForkJoinTask<?> t = find(me);
      if (t == null) synchronized (this) {
        // Count as idle before looking again: whoever adds a task after that sees it, and notifies.
        idle++;
        if (watching > 0) notifyAll();
        try { while ((t = find(me)) == null) { if (stop) { live--; notifyAll(); return; } try { wait(); } catch (InterruptedException e) {} } } finally { idle--; }
      }
      t.run();
    }
  }
  /** Forgets a forked task, if it is still the newest one of this worker: it is about to run here. */
  static void unpush(ForkJoinTask<?> t) { if (Thread.currentThread() instanceof ForkJoinWorkerThread w) synchronized (w.tasks) { if (w.tasks.peekLast() == t) w.tasks.pollLast(); } }

  public <T> T invoke(ForkJoinTask<T> t) { push(t); return t.waitResult(); } public <T> ForkJoinTask<T> submit(ForkJoinTask<T> t) { push(t); return t; } public void execute(ForkJoinTask<?> t) { push(t); } public void execute(Runnable r) { push(ForkJoinTask.loud(r)); }
  public <T> ForkJoinTask<T> submit(Callable<T> c) { return submit(ForkJoinTask.<T>adapt(c)); } public ForkJoinTask<?> submit(Runnable r) { return submit(ForkJoinTask.<Object>adapt(r, null)); } public <T> ForkJoinTask<T> submit(Runnable r, T v) { return submit(ForkJoinTask.adapt(r, v)); }
  public static void managedBlock(ManagedBlocker b) throws InterruptedException { while (!b.isReleasable() && !b.block()); }
  private boolean quiet() { return idle == workers.length && outside.isEmpty(); }
  public boolean isQuiescent() { return quiet(); } public boolean awaitQuiescence(long t, TimeUnit u) { return until(t, u, false); }
  private synchronized boolean until(long t, TimeUnit u, boolean end) { long e = System.currentTimeMillis() + u.toMillis(t); watching++; try { while (end ? !(stop && live == 0) : !quiet()) { long d = e - System.currentTimeMillis(); if (d <= 0) return false; try { wait(d); } catch (InterruptedException x) { Thread.currentThread().interrupt(); return false; } } return true; } finally { watching--; } }
  public synchronized void shutdown() { if (this != COMMON) stop = true; notifyAll(); } public List<Runnable> shutdownNow() { shutdown(); return new ArrayList<>(); } public void close() { shutdown(); until(1, TimeUnit.DAYS, true); } public boolean isShutdown() { return stop; } public synchronized boolean isTerminated() { return stop && live == 0; } public boolean awaitTermination(long t, TimeUnit u) throws InterruptedException { return this == COMMON ? until(t, u, false) && false : until(t, u, true); }
}
