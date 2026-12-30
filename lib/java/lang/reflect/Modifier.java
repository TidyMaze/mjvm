package java.lang.reflect;
public class Modifier {
  public static final int PUBLIC = 1, PRIVATE = 2, PROTECTED = 4, STATIC = 8, FINAL = 16, SYNCHRONIZED = 32, VOLATILE = 64, TRANSIENT = 128, NATIVE = 256, INTERFACE = 512, ABSTRACT = 1024, STRICT = 2048;
  public static boolean isPublic(int m) { return (m & 1) != 0; } public static boolean isPrivate(int m) { return (m & 2) != 0; } public static boolean isProtected(int m) { return (m & 4) != 0; } public static boolean isStatic(int m) { return (m & 8) != 0; }
  public static boolean isFinal(int m) { return (m & 16) != 0; } public static boolean isSynchronized(int m) { return (m & 32) != 0; } public static boolean isVolatile(int m) { return (m & 64) != 0; } public static boolean isTransient(int m) { return (m & 128) != 0; }
  public static boolean isNative(int m) { return (m & 256) != 0; } public static boolean isInterface(int m) { return (m & 512) != 0; } public static boolean isAbstract(int m) { return (m & 1024) != 0; } public static boolean isStrict(int m) { return (m & 2048) != 0; }
  public static int methodModifiers() { return 0xD3F; } public static int fieldModifiers() { return 0xDF; } public static int classModifiers() { return 0xC1F; } public static int constructorModifiers() { return 7; }
  public static String toString(int m) { StringBuilder b = new StringBuilder(); String[] n = { "public", "protected", "private", "abstract", "static", "final", "transient", "volatile", "synchronized", "native", "strictfp", "interface" }; int[] f = { 1, 4, 2, 1024, 8, 16, 128, 64, 32, 256, 2048, 512 };
    for (int i = 0; i < f.length; i++) if ((m & f[i]) != 0) b.append(b.length() > 0 ? " " : "").append(n[i]); return b.toString(); }
}
