package java.lang;
public class ThreadGroup { private final String n; public ThreadGroup(String n) { this.n = n; } public final String getName() { return n; } public final int getMaxPriority() { return 10; } public final ThreadGroup getParent() { return null; } public int activeCount() { return 1; } }
