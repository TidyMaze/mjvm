package java.lang;
public final class StringBuffer implements CharSequence, Comparable<StringBuffer>, Appendable {
  char[] v; int n;
  public StringBuffer() { v = new char[16]; } public StringBuffer(int c) { v = new char[c]; } public StringBuffer(String s) { v = new char[s.length() + 16]; append(s); } public StringBuffer(CharSequence s) { this(s.toString()); }
  private static native int putd(char[] v, int at, double d, boolean f);
  private void room(int k) { if (n + k > v.length) { char[] w = new char[Math.max(v.length * 2 + 2, n + k)]; System.arraycopy(v, 0, w, 0, n); v = w; } }
  public synchronized StringBuffer append(char c) { int i = n; if (i == v.length) room(1); v[i] = c; n = i + 1; return this; }
  public synchronized StringBuffer append(String s) { if (s == null) s = "null"; char[] c = s.value; int l = c.length; room(l); if (l < 12) { char[] w = v; int k = n; for (int i = 0; i < l; i++) w[k + i] = c[i]; } else System.arraycopy(c, 0, v, n, l); n += l; return this; }
  public synchronized StringBuffer append(int i) { if (i == Integer.MIN_VALUE) return append("-2147483648"); room(11); if (i < 0) { v[n++] = '-'; i = -i; } int d = 1, t = i; while (t >= 10) { t /= 10; d++; } int p = n + d; n = p; char[] w = v; do { w[--p] = (char) ('0' + i % 10); i /= 10; } while (i != 0); return this; }
  public synchronized StringBuffer append(long i) { return i == (int) i ? append((int) i) : append(Long.toString(i)); }
  public synchronized StringBuffer append(double d) { room(28); n += putd(v, n, d, false); return this; } public synchronized StringBuffer append(float d) { room(28); n += putd(v, n, d, true); return this; }
  public synchronized StringBuffer append(boolean b) { return append(b ? "true" : "false"); } public synchronized StringBuffer append(Object o) { return append(String.valueOf(o)); } public synchronized StringBuffer append(char[] c) { return append(new String(c)); }
  public synchronized StringBuffer append(CharSequence s) { return append(String.valueOf(s)); } public synchronized StringBuffer append(CharSequence s, int a, int b) { return append(s.toString().substring(a, b)); }
  public StringBuffer appendCodePoint(int c) { if (c < 0x10000) return append((char) c); c -= 0x10000; return append((char) (0xD800 | c >> 10)).append((char) (0xDC00 | c & 1023)); }
  private void ck(int i) { if (i < 0 || i >= n) throw new StringIndexOutOfBoundsException("index " + i + ",length " + n); }
  public synchronized int length() { return n; } public int capacity() { return v.length; } public synchronized char charAt(int i) { ck(i); return v[i]; } public synchronized void setCharAt(int i, char c) { ck(i); v[i] = c; }
  public synchronized void setLength(int l) { if (l > n) { room(l - n); for (int i = n; i < l; i++) v[i] = 0; } n = l; }
  public synchronized StringBuffer reverse() { for (int i = 0, j = n - 1; i < j; i++, j--) { char c = v[i]; v[i] = v[j]; v[j] = c; } return this; }
  public synchronized StringBuffer insert(int i, String s) { if (s == null) s = "null"; if (i < 0 || i > n) throw new StringIndexOutOfBoundsException("offset " + i + ", length " + n); int l = s.length(); room(l); System.arraycopy(v, i, v, i + l, n - i); System.arraycopy(s.value, 0, v, i, l); n += l; return this; }
  public synchronized StringBuffer insert(int i, char c) { return insert(i, String.valueOf(c)); } public synchronized StringBuffer insert(int i, int c) { return insert(i, String.valueOf(c)); } public synchronized StringBuffer insert(int i, Object c) { return insert(i, String.valueOf(c)); }
  public synchronized StringBuffer delete(int a, int b) { if (b > n) b = n; if (a < 0 || a > b) throw new StringIndexOutOfBoundsException("start " + a + ", end " + b + ", length " + n); System.arraycopy(v, b, v, a, n - b); n -= b - a; return this; }
  public synchronized StringBuffer deleteCharAt(int i) { ck(i); return delete(i, i + 1); } public synchronized StringBuffer replace(int a, int b, String s) { delete(a, b); return insert(a, s); }
  public int indexOf(String s) { return toString().indexOf(s); } public synchronized String substring(int a) { return substring(a, n); } public synchronized String substring(int a, int b) { return new String(v, a, b - a); } public CharSequence subSequence(int a, int b) { return substring(a, b); }
  public int compareTo(StringBuffer o) { return toString().compareTo(o.toString()); } public synchronized String toString() { return new String(v, 0, n); }
}
