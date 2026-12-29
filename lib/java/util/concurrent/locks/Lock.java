package java.util.concurrent.locks;
public interface Lock { void lock(); void unlock(); boolean tryLock(); boolean tryLock(long t, java.util.concurrent.TimeUnit u) throws InterruptedException; void lockInterruptibly() throws InterruptedException; Condition newCondition(); }
