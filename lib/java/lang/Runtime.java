package java.lang;
public class Runtime { private static final Runtime R = new Runtime(); public static Runtime getRuntime() { return R; } public int availableProcessors() { return 1; } public void gc() { System.gc(); } }
