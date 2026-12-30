package java.io;
public class BufferedInputStream extends InputStream {
  private final InputStream in; private final byte[] b; private int p, n;
  public BufferedInputStream(InputStream i) { this(i, 8192); } public BufferedInputStream(InputStream i, int s) { in = i; b = new byte[s]; }
  public int read() throws IOException { if (p == n) { n = in.read(b, p = 0, b.length); if (n <= 0) { n = 0; return -1; } } return b[p++] & 255; }
  public synchronized int read(byte[] d, int o, int k) throws IOException { if (p == n) { if (k >= b.length) return in.read(d, o, k); n = in.read(b, p = 0, b.length); if (n <= 0) { n = 0; return -1; } } int r = Math.min(k, n - p); System.arraycopy(b, p, d, o, r); p += r; return r; }
  public int available() throws IOException { return n - p + in.available(); } public void close() throws IOException { in.close(); }
}
