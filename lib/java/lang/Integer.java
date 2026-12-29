package java.lang;
public final class Integer extends Number implements Comparable<Integer> {
  private final int value; public static final int MAX_VALUE = 0x7fffffff, MIN_VALUE = 0x80000000, SIZE = 32, BYTES = 4;
  private static final Integer[] C = new Integer[256]; static { for (int i = 0; i < 256; i++) C[i] = new Integer(i - 128); }
  public Integer(int v) { value = v; }
  public static Integer valueOf(int i) { return i >= -128 && i < 128 ? C[i + 128] : new Integer(i); } public static Integer valueOf(String s) { return valueOf(parseInt(s)); }
  public int intValue() { return value; } public long longValue() { return value; } public float floatValue() { return value; } public double doubleValue() { return value; }
  public int hashCode() { return value; } public static int hashCode(int i) { return i; } public boolean equals(Object o) { return o instanceof Integer i && i.value == value; } public String toString() { return toString(value); }
  public static native String toString(int i); public static String toString(int i, int r) { return Long.toString(i, r); }
  public int compareTo(Integer o) { return compare(value, o.value); } public static int compare(int a, int b) { return a < b ? -1 : a == b ? 0 : 1; }
  public static int parseInt(String s) { return parseInt(s, 10); }
  public static int parseInt(String s, int r) { if (s == null) throw new NumberFormatException("Cannot parse null string: null"); long l; try { l = Long.parseLong(s, r); } catch (NumberFormatException e) { throw new NumberFormatException("For input string: \"" + s + "\"" + (r == 10 ? "" : " under radix " + r)); } if (l != (int) l) throw new NumberFormatException("For input string: \"" + s + "\"" + (r == 10 ? "" : " under radix " + r)); return (int) l; }
  public static String toBinaryString(int i) { return Long.uns(i & 0xffffffffL, 1); } public static String toHexString(int i) { return Long.uns(i & 0xffffffffL, 4); } public static String toOctalString(int i) { return Long.uns(i & 0xffffffffL, 3); }
  public static int max(int a, int b) { return a > b ? a : b; } public static int min(int a, int b) { return a < b ? a : b; } public static int sum(int a, int b) { return a + b; } public static int signum(int a) { return a > 0 ? 1 : a < 0 ? -1 : 0; }
  public static int bitCount(int i) { i -= i >>> 1 & 0x55555555; i = (i & 0x33333333) + (i >>> 2 & 0x33333333); return (i + (i >>> 4) & 0x0f0f0f0f) * 0x01010101 >>> 24; }
  public static int numberOfLeadingZeros(int i) { if (i <= 0) return i == 0 ? 32 : 0; int n = 31; if (i >= 1 << 16) { n -= 16; i >>>= 16; } if (i >= 1 << 8) { n -= 8; i >>>= 8; } if (i >= 1 << 4) { n -= 4; i >>>= 4; } if (i >= 1 << 2) { n -= 2; i >>>= 2; } return n - (i >>> 1); }
  public static int numberOfTrailingZeros(int i) { return i == 0 ? 32 : 31 - numberOfLeadingZeros(i & -i); } public static int highestOneBit(int i) { return i == 0 ? 0 : MIN_VALUE >>> numberOfLeadingZeros(i); } public static int lowestOneBit(int i) { return i & -i; }
  public static int rotateLeft(int i, int d) { return i << d | i >>> -d; } public static int rotateRight(int i, int d) { return i >>> d | i << -d; } public static int reverse(int i) { int r = 0; for (int k = 0; k < 32; k++) { r = r << 1 | i & 1; i >>>= 1; } return r; }
  public static int divideUnsigned(int a, int b) { return (int) ((a & 0xffffffffL) / (b & 0xffffffffL)); } public static int remainderUnsigned(int a, int b) { return (int) ((a & 0xffffffffL) % (b & 0xffffffffL)); } public static long toUnsignedLong(int i) { return i & 0xffffffffL; } public static int compareUnsigned(int a, int b) { return compare(a ^ MIN_VALUE, b ^ MIN_VALUE); }
}
