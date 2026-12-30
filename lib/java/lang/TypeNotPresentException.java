package java.lang;
public class TypeNotPresentException extends RuntimeException { private final String n; public TypeNotPresentException(String n, Throwable c) { super("Type " + n + " not present", c); this.n = n; } public String typeName() { return n; } }
