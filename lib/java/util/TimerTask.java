package java.util;
public abstract class TimerTask implements Runnable { long at, every; boolean off; public boolean cancel() { boolean b = !off; off = true; return b; } public long scheduledExecutionTime() { return at; } }
