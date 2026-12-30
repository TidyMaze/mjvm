package java.nio.file;
public class NoSuchFileException extends FileSystemException { public NoSuchFileException(String f) { super(f); } public NoSuchFileException(String f, String o, String m) { super(f, o, m); } }
