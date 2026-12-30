package java.lang;
public class Runtime { private static final Runtime R = new Runtime(); public static Runtime getRuntime() { return R; } public int availableProcessors() { return Thread.processors0(); } public void gc() { System.gc(); }
  public long totalMemory() { return 256L << 20; } public long maxMemory() { return 1L << 30; } public long freeMemory() { return 128L << 20; } public Process exec(String s) throws java.io.IOException { throw new java.io.IOException("Cannot run program \"" + s + "\": not supported by mjvm"); } public Process exec(String[] s) throws java.io.IOException { return exec(s[0]); } public Process exec(String[] s, String[] e, java.io.File d) throws java.io.IOException { return exec(s[0]); } public void addShutdownHook(Thread t) {} public void exit(int c) { System.exit(c); } public void halt(int c) { System.exit(c); }
public boolean removeShutdownHook(Thread t) { return false; }
}
