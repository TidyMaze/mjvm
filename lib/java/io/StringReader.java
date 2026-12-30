package java.io;
public class StringReader extends Reader { private final String s; private int p; public StringReader(String s) { this.s = s; } public int read() { return p < s.length() ? s.charAt(p++) : -1; } public int read(char[] c, int o, int n) { if (p >= s.length()) return -1; int i = 0; while (i < n && p < s.length()) c[o + i++] = s.charAt(p++); return i; } public boolean ready() { return true; } public void close() {}
  private int m; public boolean markSupported() { return true; } public void mark(int l) { m = p; } public void reset() { p = m; } public long skip(long n) { long k = Math.min(n, s.length() - p); p += (int) k; return k; }
}
