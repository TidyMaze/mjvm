package java.nio.charset;
public class UnsupportedCharsetException extends IllegalArgumentException { public UnsupportedCharsetException(String n) { super(String.valueOf(n)); } public String getCharsetName() { return getMessage(); } }
