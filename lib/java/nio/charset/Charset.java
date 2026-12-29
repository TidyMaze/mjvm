package java.nio.charset;
/** Tout est traité comme de l'UTF-8. */
public class Charset { final String n; Charset(String n) { this.n = n; } public static Charset forName(String n) { return new Charset(n); } public static Charset defaultCharset() { return StandardCharsets.UTF_8; } public String name() { return n; } public String toString() { return n; } }
