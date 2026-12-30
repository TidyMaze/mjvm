package java.util.concurrent;
public class ThreadLocalRandom extends java.util.Random { private static final ThreadLocal<ThreadLocalRandom> R = ThreadLocal.withInitial(ThreadLocalRandom::new); private ThreadLocalRandom() {} public static ThreadLocalRandom current() { return R.get(); } }
