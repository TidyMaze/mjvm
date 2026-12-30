package java.util.concurrent;
public class ForkJoinWorkerThread extends Thread { private final ForkJoinPool p; final java.util.ArrayDeque<ForkJoinTask<?>> tasks = new java.util.ArrayDeque<>(); protected ForkJoinWorkerThread(ForkJoinPool p) { this.p = p; setDaemon(true); } public ForkJoinPool getPool() { return p; } public void run() { p.work(this); } }
