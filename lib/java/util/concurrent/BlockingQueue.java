package java.util.concurrent;
public interface BlockingQueue<E> extends java.util.Queue<E> { void put(E e) throws InterruptedException; E take() throws InterruptedException; E poll(long t, TimeUnit u) throws InterruptedException;
boolean offer(E e, long t, TimeUnit u) throws InterruptedException; int remainingCapacity(); default int drainTo(java.util.Collection<? super E> c) { return drainTo(c, Integer.MAX_VALUE); } default int drainTo(java.util.Collection<? super E> c, int m) { int n = 0; E e; while (n < m && (e = poll()) != null) { c.add(e); n++; } return n; }
}
