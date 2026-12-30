package java.util.concurrent;
public class ForkJoinWorkerThread extends Thread { private final ForkJoinPool p; protected ForkJoinWorkerThread(ForkJoinPool p) { this.p = p; setDaemon(true); } public ForkJoinPool getPool() { return p; } }
