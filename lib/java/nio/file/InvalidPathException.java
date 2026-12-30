package java.nio.file;
public class InvalidPathException extends IllegalArgumentException { public InvalidPathException(String i, String r) { super(r + ": " + i); }
public String getInput() { return getMessage(); }
}
