package java.util;
public class MissingResourceException extends RuntimeException { private final String c, k; public MissingResourceException(String m, String c, String k) { super(m); this.c = c; this.k = k; } public String getClassName() { return c; } public String getKey() { return k; } }
