package java.nio.charset;
public class UnmappableCharacterException extends CharacterCodingException { private final int n; public UnmappableCharacterException(int n) { this.n = n; } public int getInputLength() { return n; } public String getMessage() { return "Input length = " + n; } }
