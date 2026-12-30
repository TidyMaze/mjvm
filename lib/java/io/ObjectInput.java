package java.io;
public interface ObjectInput extends DataInput, AutoCloseable { Object readObject() throws ClassNotFoundException, IOException; int read() throws IOException; int read(byte[] b, int o, int n) throws IOException; void close() throws IOException; }
