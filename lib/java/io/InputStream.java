package java.io;
public abstract class InputStream implements Closeable {
  public abstract int read() throws IOException;
  public int read(byte[] b) throws IOException { return read(b, 0, b.length); }
  public int read(byte[] b, int o, int n) throws IOException { java.util.Objects.checkFromIndexSize(o, n, b.length); if (n == 0) return 0; int c = read(); if (c < 0) return -1; b[o] = (byte) c; int i = 1; for (; i < n && available() > 0 && (c = read()) >= 0; i++) b[o + i] = (byte) c; return i; }
  public int available() throws IOException { return 0; }
  public byte[] readNBytes(int max) throws IOException { byte[] b = new byte[Math.min(max, 8192)]; int n = 0, r; while (n < max && (r = read(b, n, b.length - n)) >= 0) { n += r; if (n == b.length && n < max) b = java.util.Arrays.copyOf(b, (int) Math.min(max, n * 2L)); } return n == b.length ? b : java.util.Arrays.copyOf(b, n); }
  public byte[] readAllBytes() throws IOException { return readNBytes(Integer.MAX_VALUE - 8); }
  public long skip(long n) throws IOException { long k = n; while (k > 0 && read() >= 0) k--; return n - k; }
  public long transferTo(OutputStream o) throws IOException { byte[] b = new byte[8192]; long t = 0; for (int r; (r = read(b)) >= 0; t += r) o.write(b, 0, r); return t; }
  public void mark(int n) {} public void reset() throws IOException { throw new IOException("mark/reset not supported"); } public boolean markSupported() { return false; }
  public void close() throws IOException {}
public int readNBytes(byte[] b, int o, int n) throws IOException { int k = 0, x; while (k < n && (x = read(b, o + k, n - k)) > 0) k += x; return k; } public void skipNBytes(long n) throws IOException { while (n > 0) { long k = skip(n); if (k <= 0) { if (read() < 0) throw new EOFException(); k = 1; } n -= k; } } public static InputStream nullInputStream() { return new ByteArrayInputStream(new byte[0]); }
}
