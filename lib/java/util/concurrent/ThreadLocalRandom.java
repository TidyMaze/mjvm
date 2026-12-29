package java.util.concurrent;
public class ThreadLocalRandom extends java.util.Random { private static final ThreadLocalRandom R = new ThreadLocalRandom(); public static ThreadLocalRandom current() { return R; } }
