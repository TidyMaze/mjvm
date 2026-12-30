package java.io;
public class InvalidClassException extends IOException { public InvalidClassException(String m) { super(m); } public InvalidClassException(String c, String m) { super(c + "; " + m); } }
