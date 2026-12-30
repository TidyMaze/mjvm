package java.nio.file;
public interface DirectoryStream<T> extends java.io.Closeable, Iterable<T> { interface Filter<T> { boolean accept(T t) throws java.io.IOException; } }
