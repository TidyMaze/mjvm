package java.nio.file;
public class FileAlreadyExistsException extends FileSystemException { public FileAlreadyExistsException(String f) { super(f); } public FileAlreadyExistsException(String f, String o, String m) { super(f, o, m); } }
