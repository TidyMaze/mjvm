package java.util.concurrent;
public class CyclicBarrier { private final int p; private int n, g; private final Runnable a; public CyclicBarrier(int p) { this(p, null); } public CyclicBarrier(int p, Runnable a) { this.p = p; this.a = a; } public synchronized int await() throws InterruptedException, BrokenBarrierException { int i = p - ++n, k = g; if (i == 0) { if (a != null) a.run(); n = 0; g++; notifyAll(); return 0; } while (g == k) wait(); return i; }
public int getParties() { return p; } public synchronized int getNumberWaiting() { return n; } public boolean isBroken() { return false; }
}
