import java.lang.invoke.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import java.util.concurrent.locks.*;
import java.util.function.*;
import java.util.stream.*;

/** Threads that really run at the same time: every result is the same whatever the order. */
public class Cores {
  static final int T = 4;
  interface Body { void run(int id) throws Exception; }
  static void together(int threads, Body b) throws Exception {
    CountDownLatch go = new CountDownLatch(1); List<Throwable> bad = Collections.synchronizedList(new ArrayList<>()); Thread[] t = new Thread[threads];
    for (int i = 0; i < threads; i++) { int id = i; t[i] = new Thread(() -> { try { go.await(); b.run(id); } catch (Throwable e) { bad.add(e); } }); t[i].start(); }
    go.countDown(); for (Thread x : t) x.join();
    if (!bad.isEmpty()) { System.out.println("failed: " + bad); bad.get(0).printStackTrace(); }
  }

  static int plain; static volatile int turn; static volatile boolean ready; static int data;
  static class Node { final int v; final Node next; final String s; Node(int v, Node next) { this.v = v; this.next = next; s = "n" + v; } }
  static long check(Node n) { long h = 0; for (; n != null; n = n.next) { if (!n.s.equals("n" + n.v)) throw new AssertionError(n.s); h = h * 31 + n.v; } return h; }

  interface Shape { int area(); } record Sq(int a) implements Shape { public int area() { return a * a; } } record Re(int a, int b) implements Shape { public int area() { return a * b; } }
  record Tr(int b, int h) implements Shape { public int area() { return b * h / 2; } } record Un() implements Shape { public int area() { return 1; } } enum Fix implements Shape { A, B { public int area() { return 9; } }; public int area() { return 5; } }

  static class Slow { static final int[] TABLE = new int[1000]; static int runs; static { for (int i = 0; i < 1000; i++) TABLE[i] = i * i; runs++; try { Thread.sleep(5); } catch (InterruptedException e) {} } }

  static class Fib extends RecursiveTask<Integer> { final int n; Fib(int n) { this.n = n; } protected Integer compute() { if (n < 2) return n; Fib a = new Fib(n - 1); a.fork(); return new Fib(n - 2).compute() + a.join(); } }
  static class Sort extends RecursiveAction { final int[] a; final int from, to; Sort(int[] a, int f, int t) { this.a = a; from = f; to = t; } protected void compute() { if (to - from < 500) { Arrays.sort(a, from, to); return; } int m = (from + to) >>> 1; invokeAll(new Sort(a, from, m), new Sort(a, m, to)); int[] b = Arrays.copyOfRange(a, from, m); for (int i = 0, j = m, k = from; i < b.length; ) a[k++] = j < to && a[j] < b[i] ? a[j++] : b[i++]; } }

  int cell; static final VarHandle CELL, BYTES; volatile long wide; volatile String ref; static final AtomicLongFieldUpdater<Cores> WIDE = AtomicLongFieldUpdater.newUpdater(Cores.class, "wide"); static final AtomicReferenceFieldUpdater<Cores, String> REF = AtomicReferenceFieldUpdater.newUpdater(Cores.class, String.class, "ref");
  static { try { CELL = MethodHandles.lookup().findVarHandle(Cores.class, "cell", int.class); BYTES = MethodHandles.arrayElementVarHandle(byte[].class); } catch (Exception e) { throw new Error(e); } }

  static int depth(int n) { return n == 0 ? 0 : 1 + depth(n - 1); }
  static int forever(int n) { return forever(n + 1) + 1; }

  public static void main(String[] args) throws Exception {
    // Atomics, also mixed with plain writes
    AtomicInteger i = new AtomicInteger(); AtomicLong l = new AtomicLong(); AtomicReference<Node> stack = new AtomicReference<>(); LongAdder adder = new LongAdder(); AtomicIntegerArray arr = new AtomicIntegerArray(8); AtomicBoolean lock = new AtomicBoolean(); int[] guarded = new int[1];
    together(T, id -> { for (int k = 0; k < 20000; k++) { i.incrementAndGet(); l.addAndGet(k); adder.add(2); arr.getAndIncrement(k & 7); int v = k; stack.updateAndGet(n -> new Node(v, null)); while (!lock.compareAndSet(false, true)) Thread.onSpinWait(); guarded[0]++; lock.set(false); } });
    System.out.println(i + " " + l + " " + adder + " " + arr + " " + check(stack.get()) + " " + guarded[0]);
    Cores c = new Cores(); byte[] bytes = new byte[4];
    together(T, id -> { for (int k = 0; k < 5000; k++) { CELL.getAndAdd(c, 3); WIDE.incrementAndGet(c); REF.getAndUpdate(c, s -> s == null ? "x" : s.length() < 50 ? s + "x" : "x"); byte b; do b = (byte) BYTES.getVolatile(bytes, id); while (!BYTES.compareAndSet(bytes, id, b, (byte) (b + 1))); } });
    System.out.println(c.cell + " " + c.wide + " " + c.ref.length() + " " + Arrays.toString(bytes));

    // Monitors: counters, nesting, wait and notify, static and instance
    Object m = new Object();
    together(T, id -> { for (int k = 0; k < 20000; k++) synchronized (m) { synchronized (m) { plain++; } } }); System.out.println(plain);
    together(3, id -> { for (int k = 0; k < 500; k++) synchronized (m) { while (turn != id) m.wait(); turn = (id + 1) % 3; plain++; m.notifyAll(); } }); System.out.println(plain + " " + turn);
    ReentrantLock rl = new ReentrantLock(); Condition full = rl.newCondition(), empty = rl.newCondition(); ArrayDeque<Integer> box = new ArrayDeque<>(); long[] got = new long[T];
    together(T, id -> { for (int k = 0; k < 3000; k++) { rl.lock(); try { if (id % 2 == 0) { while (box.size() == 5) full.await(); box.add(k); empty.signal(); } else { while (box.isEmpty()) empty.await(); got[id] += box.poll(); full.signal(); } } finally { rl.unlock(); } } }); System.out.println(Arrays.stream(got).sum() + " " + box);

    // Publication through a volatile field, and store then load
    for (int round = 0; round < 200; round++) { data = 0; ready = false; int r = round; Thread w = new Thread(() -> { data = r + 1; ready = true; }); w.start(); while (!ready) Thread.onSpinWait(); if (data != r + 1) System.out.println("stale " + data); w.join(); }
    AtomicInteger both = new AtomicInteger(); int[][] seen = new int[2][5000]; Dekker d = new Dekker(); CyclicBarrier bar = new CyclicBarrier(2);
    together(2, id -> { for (int k = 1; k <= 5000; k++) { if (id == 0) { d.x = k; seen[0][k - 1] = d.y; } else { d.y = k; seen[1][k - 1] = d.x; } if (k % 500 == 0) bar.await(); } }); for (int k = 0; k < 5000; k++) if (seen[0][k] < k + 1 && seen[1][k] < k + 1) both.incrementAndGet(); System.out.println("both late " + both);

    // Class initialization, interface calls and lambdas seen for the first time by several threads
    together(T, id -> { int s = 0; for (int x : Slow.TABLE) s += x; if (s != 332833500) throw new AssertionError(s); }); System.out.println(Slow.runs);
    Shape[] shapes = { new Sq(3), new Re(2, 5), new Tr(4, 3), new Un(), Fix.A, Fix.B, () -> 7 }; long[] areas = new long[T];
    together(T, id -> { for (int k = 0; k < 100000; k++) areas[id] += shapes[(k * 7 + k / 13) % shapes.length].area(); }); System.out.println(Arrays.stream(areas).distinct().count() + " " + areas[0]);

    // Allocation and collections, with structures that stay alive
    long[] sums = new long[T]; Node[][] kept = new Node[T][50];
    together(T, id -> { for (int k = 0; k < 400; k++) { Node n = null; for (int q = 0; q < 1000; q++) n = new Node(q ^ k, n); sums[id] += check(n); kept[id][k % 50] = n; if (k % 100 == 0) { byte[] big = new byte[3 << 20]; big[big.length - 1] = 1; } } for (Node n : kept[id]) sums[id] ^= check(n); }); System.out.println(Arrays.stream(sums).distinct().count() + " " + sums[0]);
    together(T, id -> { int s = 0; for (int k = 0; k < 20; k++) { s += depth(5000); try { forever(0); } catch (StackOverflowError e) { s++; } } if (s != 100020) throw new AssertionError(s); });
    String[][] names = new String[T][]; together(T, id -> names[id] = IntStream.range(0, 2000).mapToObj(k -> ("key" + k).intern()).toArray(String[]::new)); boolean same = true; for (int k = 0; k < 2000; k++) for (int t = 1; t < T; t++) same &= names[t][k] == names[0][k]; System.out.println("interned " + same);

    // Collections
    ConcurrentHashMap<Integer, Integer> chm = new ConcurrentHashMap<>(); ConcurrentSkipListMap<Integer, Integer> skip = new ConcurrentSkipListMap<>(); Set<Integer> set = ConcurrentHashMap.newKeySet(); Map<String, Integer> sync = Collections.synchronizedMap(new TreeMap<>()); CopyOnWriteArrayList<Integer> cow = new CopyOnWriteArrayList<>(); ConcurrentLinkedQueue<Integer> clq = new ConcurrentLinkedQueue<>(); Vector<Integer> vec = new Vector<>(); StringBuffer sb = new StringBuffer(); Hashtable<Integer, Integer> ht = new Hashtable<>(); AtomicInteger made = new AtomicInteger();
    together(T, id -> { for (int k = 0; k < 4000; k++) { chm.merge(k % 1000, 1, Integer::sum); skip.merge(k % 100, k, Integer::max); set.add(k * (id + 1)); sync.merge("k" + k % 10, 1, Integer::sum); if (k < 100) cow.add(id); clq.add(k); vec.add(k); sb.append("ab"); ht.put(k, k); chm.computeIfAbsent(-k / 100 - 1, q -> { made.incrementAndGet(); return 0; }); if (chm.get(k % 1000) < 1) throw new AssertionError(); if (k % 500 == 0) { int s = 0; for (int v : skip.values()) s += v; for (int v : chm.values()) s += v; } } });
    System.out.println(chm.size() + " " + chm.values().stream().mapToInt(x -> x).sum() + " " + made + " " + skip.lastEntry() + " " + set.size() + " " + sync + " " + cow.size() + " " + clq.size() + " " + vec.size() + " " + sb.length() + " " + ht.size() + " " + sb.toString().replace("ab", "").length());
    BlockingQueue<Integer> q = new LinkedBlockingQueue<>(10); AtomicLong eaten = new AtomicLong(); together(T, id -> { for (int k = 0; k < 5000; k++) if (id % 2 == 0) q.put(k); else eaten.addAndGet(q.take()); }); System.out.println(eaten + " " + q.size());

    // Pools, futures, fork and join
    ExecutorService pool = Executors.newFixedThreadPool(T); List<Future<Integer>> fs = new ArrayList<>(); for (int k = 0; k < 2000; k++) { int v = k; fs.add(pool.submit(() -> v * v % 1000)); } int total = 0; for (Future<Integer> f : fs) total += f.get(); pool.shutdown(); System.out.println(total + " " + pool.awaitTermination(10, TimeUnit.SECONDS));
    System.out.println(new Fib(22).fork().join() + " " + ForkJoinPool.commonPool().invoke(new Fib(20)) + " " + new ForkJoinPool(3).submit(new Fib(18)).get()); int[] big = new Random(5).ints(200000, 0, 1 << 20).toArray(), copy = big.clone(); new ForkJoinPool(T).invoke(new Sort(big, 0, big.length)); Arrays.sort(copy); System.out.println(Arrays.equals(big, copy));
    CompletableFuture<Integer> sum = CompletableFuture.completedFuture(0); for (int k = 0; k < 300; k++) { int v = k; sum = sum.thenCombine(CompletableFuture.supplyAsync(() -> v), Integer::sum); } System.out.println(sum.get() + " " + CompletableFuture.allOf(IntStream.range(0, 50).mapToObj(k -> CompletableFuture.runAsync(adder::increment)).toArray(CompletableFuture[]::new)).thenApply(x -> adder.sum()).get());

    // Parking, interruption, semaphores, thread locals, uncaught exceptions
    Thread[] pp = new Thread[2]; AtomicInteger ball = new AtomicInteger(); for (int k = 0; k < 2; k++) { int id = k; pp[k] = new Thread(() -> { for (int n = 0; n < 2000; n++) { while (ball.get() % 2 != id) LockSupport.park(); ball.incrementAndGet(); LockSupport.unpark(pp[1 - id]); } }); } for (Thread t : pp) t.start(); for (Thread t : pp) t.join(); System.out.println(ball);
    AtomicInteger stopped = new AtomicInteger(); Thread[] sl = new Thread[T]; for (int k = 0; k < T; k++) { int id = k; sl[k] = new Thread(() -> { try { if (id % 2 == 0) Thread.sleep(60000); else synchronized (m) { m.wait(); } } catch (InterruptedException e) { stopped.incrementAndGet(); } }); sl[k].start(); } for (Thread t : sl) { Thread.sleep(2); t.interrupt(); t.join(); } System.out.println(stopped);
    Semaphore sem = new Semaphore(2); AtomicInteger in = new AtomicInteger(), most = new AtomicInteger(); ThreadLocal<int[]> tl = ThreadLocal.withInitial(() -> new int[1]); int[] tls = new int[T]; together(T, id -> { for (int k = 0; k < 1000; k++) { sem.acquire(); int n = in.incrementAndGet(); most.accumulateAndGet(n, Math::max); in.decrementAndGet(); sem.release(); tl.get()[0]++; } tls[id] = tl.get()[0]; }); System.out.println(in + " " + (most.get() <= 2) + " " + Arrays.toString(tls));
    Random shared = new Random(7); long[] rs = new long[T]; together(T, id -> { for (int k = 0; k < 10000; k++) rs[id] += shared.nextInt(1000); }); System.out.println(Arrays.stream(rs).sum());
    ReentrantReadWriteLock rw = new ReentrantReadWriteLock(); int[] pair = new int[2]; together(T, id -> { for (int k = 0; k < 5000; k++) if (id == 0) { rw.writeLock().lock(); pair[0]++; pair[1]++; rw.writeLock().unlock(); } else { rw.readLock().lock(); if (pair[0] != pair[1]) throw new AssertionError(); rw.readLock().unlock(); } }); System.out.println(Arrays.toString(pair));
    AtomicInteger caught = new AtomicInteger(); Thread[] th = new Thread[20]; for (int k = 0; k < 20; k++) { th[k] = new Thread(() -> { throw new IllegalStateException("x"); }); th[k].setUncaughtExceptionHandler((t, e) -> caught.incrementAndGet()); th[k].start(); } for (Thread t : th) t.join(); System.out.println(caught);
    System.out.println(Runtime.getRuntime().availableProcessors() > 0);
  }
  static class Dekker { volatile int x, y; }
}
