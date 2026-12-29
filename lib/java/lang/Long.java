package java.lang;
public final class Long extends Number implements Comparable<Long> {
  private final long value; public static final long MAX_VALUE = 0x7fffffffffffffffL, MIN_VALUE = 0x8000000000000000L; public static final int SIZE = 64, BYTES = 8;
  private static final Long[] C = new Long[256]; static { for (int i = 0; i < 256; i++) C[i] = new Long(i - 128); }
  public Long(long v) { value = v; } public static Long valueOf(long i) { return i >= -128 && i < 128 ? C[(int) i + 128] : new Long(i); } public static Long valueOf(String s) { return valueOf(parseLong(s)); }
  public int intValue() { return (int) value; } public long longValue() { return value; } public float floatValue() { return value; } public double doubleValue() { return value; }
  public int hashCode() { return hashCode(value); } public static int hashCode(long i) { return (int) (i ^ i >>> 32); } public boolean equals(Object o) { return o instanceof Long i && i.value == value; } public String toString() { return toString(value); }
  public static native String toString(long i);
  public static String toString(long i, int r) { if (r == 10) return toString(i); StringBuilder b = new StringBuilder(); boolean g = i < 0; if (i == 0) return "0"; while (i != 0) { int d = (int) Math.abs(i % r); b.append(Character.forDigit(d, r)); i /= r; } return (g ? b.append('-') : b).reverse().toString(); }
  static String uns(long i, int sh) { if (i == 0) return "0"; char[] c = new char[64]; int p = 64; while (i != 0) { c[--p] = Character.forDigit((int) i & (1 << sh) - 1, 16); i >>>= sh; } return new String(c, p, 64 - p); }
  public static String toHexString(long i) { return uns(i, 4); } public static String toBinaryString(long i) { return uns(i, 1); }
  public int compareTo(Long o) { return compare(value, o.value); } public static int compare(long a, long b) { return a < b ? -1 : a == b ? 0 : 1; }
  public static long parseLong(String s) { return parseLong(s, 10); }
  public static long parseLong(String s, int r) { if (s == null) throw new NumberFormatException("Cannot parse null string: null"); int i = 0, n = s.length(); boolean g = false; if (n > 0 && (s.charAt(0) == '-' || s.charAt(0) == '+')) { g = s.charAt(0) == '-'; i = 1; } if (i == n) throw new NumberFormatException("For input string: \"" + s + "\""); long v = 0; for (; i < n; i++) { int d = Character.digit(s.charAt(i), r); long w = v * r - d; if (d < 0 || v < MIN_VALUE / r || w > v) throw new NumberFormatException("For input string: \"" + s + "\""); v = w; } if (!g && v == MIN_VALUE) throw new NumberFormatException("For input string: \"" + s + "\""); return g ? v : -v; }
  public static long max(long a, long b) { return a > b ? a : b; } public static long min(long a, long b) { return a < b ? a : b; } public static long sum(long a, long b) { return a + b; } public static int signum(long a) { return a > 0 ? 1 : a < 0 ? -1 : 0; }
  public static int bitCount(long i) { return Integer.bitCount((int) i) + Integer.bitCount((int) (i >>> 32)); } public static int numberOfLeadingZeros(long i) { int h = (int) (i >>> 32); return h == 0 ? 32 + Integer.numberOfLeadingZeros((int) i) : Integer.numberOfLeadingZeros(h); } public static int numberOfTrailingZeros(long i) { int l = (int) i; return l == 0 ? 32 + Integer.numberOfTrailingZeros((int) (i >>> 32)) : Integer.numberOfTrailingZeros(l); }
  public static long rotateLeft(long i, int d) { return i << d | i >>> -d; } public static long rotateRight(long i, int d) { return i >>> d | i << -d; }
}
