package java.io;
public class FileInputStream extends InputStream {
  private final int fd; private final byte[] one = new byte[1];
  FileInputStream(int fd) { this.fd = fd; } public static InputStream stdin() { return new BufferedInputStream(new FileInputStream(0)); }
  public FileInputStream(String p) throws FileNotFoundException { fd = FileIO.open(p, 0); if (fd < 0) throw new FileNotFoundException(p + (FileIO.stat(p, 1) == 1 ? " (Is a directory)" : " (No such file or directory)")); }
  public FileInputStream(File f) throws FileNotFoundException { this(f.getPath()); }
  public int read() throws IOException { return read(one, 0, 1) < 0 ? -1 : one[0] & 255; }
  public int read(byte[] b, int o, int n) throws IOException { java.util.Objects.checkFromIndexSize(o, n, b.length); if (n == 0) return 0; int r; while ((r = FileIO.read(fd, b, o, n)) == -2) Thread.yield(); return r; }
  public void close() { FileIO.close(fd); }
}
