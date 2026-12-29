package java.io;
public abstract class Reader implements Closeable { public abstract int read() throws IOException; public void close() throws IOException {} }
