package java.util.concurrent.locks;
public interface Condition { void await() throws InterruptedException; boolean await(long t, java.util.concurrent.TimeUnit u) throws InterruptedException; void signal(); void signalAll(); }
