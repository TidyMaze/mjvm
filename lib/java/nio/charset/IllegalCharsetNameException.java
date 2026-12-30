package java.nio.charset;
public class IllegalCharsetNameException extends IllegalArgumentException { public IllegalCharsetNameException(String n) { super(String.valueOf(n)); } public String getCharsetName() { return getMessage(); } }
