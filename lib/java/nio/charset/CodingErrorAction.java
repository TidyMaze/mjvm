package java.nio.charset;
public class CodingErrorAction { private final String n; private CodingErrorAction(String n) { this.n = n; } public static final CodingErrorAction IGNORE = new CodingErrorAction("IGNORE"), REPLACE = new CodingErrorAction("REPLACE"), REPORT = new CodingErrorAction("REPORT"); public String toString() { return n; } }
