package java.nio.charset;
public class MalformedInputException extends CharacterCodingException { private final int n; public MalformedInputException(int n) { this.n = n; } public int getInputLength() { return n; } public String getMessage() { return "Input length = " + n; } }
