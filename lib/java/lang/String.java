package java.lang;
import java.util.*;
public final class String implements Comparable<String>, CharSequence, java.io.Serializable {
  final char[] value; private int hash;
  public static final Comparator<String> CASE_INSENSITIVE_ORDER = (a, b) -> a.compareToIgnoreCase(b);
  public String() { value = new char[0]; }
  public String(String s) { value = s.value; }
  public String(char[] c) { value = c.clone(); }
  public String(char[] c, int o, int n) { if (o < 0 || n < 0 || o + n > c.length) throw new StringIndexOutOfBoundsException("offset " + o + ", count " + n + ", length " + c.length); value = new char[n]; System.arraycopy(c, o, value, 0, n); }
  String(char[] c, boolean own) { value = c; }
  public String(byte[] b) { char[] c = new char[b.length]; int n = 0; for (int i = 0; i < b.length; ) { int x = b[i++] & 255; if (x >= 240) { x = ((x & 7) << 18 | (b[i] & 63) << 12 | (b[i + 1] & 63) << 6 | (b[i + 2] & 63)) - 0x10000; i += 3; c[n++] = (char) (0xD800 | x >> 10); x = 0xDC00 | x & 1023; } else if (x >= 224) { x = (x & 15) << 12 | (b[i] & 63) << 6 | (b[i + 1] & 63); i += 2; } else if (x >= 192) x = (x & 31) << 6 | (b[i++] & 63); c[n++] = (char) x; } value = Arrays.copyOf(c, n); }
  public native String intern(); public native boolean equals(Object o);
  public int length() { return value.length; } public boolean isEmpty() { return value.length == 0; }
  public char charAt(int i) { char[] v = value; if (i < 0 || i >= v.length) throw new StringIndexOutOfBoundsException("Index " + i + " out of bounds for length " + v.length); return v[i]; }
  public int codePointAt(int i) { char a = charAt(i); return a >= 0xD800 && a < 0xDC00 && i + 1 < value.length ? 0x10000 + ((a & 1023) << 10) + (value[i + 1] & 1023) : a; }
  public int hashCode() { int h = hash; if (h == 0) { for (char c : value) h = h * 31 + c; hash = h; } return h; }
  public String toString() { return this; } public char[] toCharArray() { return value.clone(); }
  public int compareTo(String o) { char[] a = value, b = o.value; int n = Math.min(a.length, b.length); for (int i = 0; i < n; i++) if (a[i] != b[i]) return a[i] - b[i]; return a.length - b.length; }
  public int compareToIgnoreCase(String o) { return toLowerCase().compareTo(o.toLowerCase()); }
  public boolean equalsIgnoreCase(String o) { return o != null && o.length() == length() && compareToIgnoreCase(o) == 0; }
  public boolean contentEquals(CharSequence c) { return equals(c.toString()); }
  public String substring(int a) { return substring(a, value.length); }
  public String substring(int a, int b) { if (a < 0 || b > value.length || a > b) throw new StringIndexOutOfBoundsException("begin " + a + ", end " + b + ", length " + value.length); if (a == 0 && b == value.length) return this; char[] c = new char[b - a]; System.arraycopy(value, a, c, 0, b - a); return new String(c, true); }
  public CharSequence subSequence(int a, int b) { return substring(a, b); }
  public int indexOf(int c) { return indexOf(c, 0); }
  public int indexOf(int c, int f) { char[] v = value; for (int i = Math.max(f, 0); i < v.length; i++) if (v[i] == c) return i; return -1; }
  public int lastIndexOf(int c) { char[] v = value; for (int i = v.length - 1; i >= 0; i--) if (v[i] == c) return i; return -1; }
  public boolean startsWith(String s, int o) { char[] a = value, b = s.value; if (o < 0 || o + b.length > a.length) return false; for (int i = 0; i < b.length; i++) if (a[o + i] != b[i]) return false; return true; }
  public boolean startsWith(String s) { return startsWith(s, 0); } public boolean endsWith(String s) { return startsWith(s, value.length - s.value.length); }
  public int indexOf(String s) { return indexOf(s, 0); }
  public int indexOf(String s, int f) { for (int i = Math.max(f, 0), n = value.length - s.value.length; i <= n; i++) if (startsWith(s, i)) return i; return -1; }
  public int lastIndexOf(String s) { for (int i = value.length - s.value.length; i >= 0; i--) if (startsWith(s, i)) return i; return -1; }
  public boolean contains(CharSequence s) { return indexOf(s.toString()) >= 0; }
  public String concat(String s) { return this + s; }
  public String replace(char a, char b) { char[] c = value.clone(); for (int i = 0; i < c.length; i++) if (c[i] == a) c[i] = b; return new String(c, true); }
  public String replace(CharSequence x, CharSequence y) { String a = x.toString(), b = y.toString(); StringBuilder r = new StringBuilder(); int i = 0, j; if (a.isEmpty()) { r.append(b); for (char c : value) r.append(c).append(b); return r.toString(); } while ((j = indexOf(a, i)) >= 0) { r.append(this, i, j).append(b); i = j + a.length(); } return i == 0 ? this : r.append(this, i, value.length).toString(); }
  public String toLowerCase() { char[] c = value.clone(); for (int i = 0; i < c.length; i++) c[i] = Character.toLowerCase(c[i]); return new String(c, true); }
  public String toUpperCase() { char[] c = value.clone(); for (int i = 0; i < c.length; i++) c[i] = Character.toUpperCase(c[i]); return new String(c, true); }
  public String trim() { int a = 0, b = value.length; while (a < b && value[a] <= ' ') a++; while (b > a && value[b - 1] <= ' ') b--; return substring(a, b); }
  public String strip() { return trim(); } public boolean isBlank() { return trim().isEmpty(); }
  public String repeat(int n) { if (n < 0) throw new IllegalArgumentException("count is negative: " + n); StringBuilder b = new StringBuilder(value.length * n); while (n-- > 0) b.append(this); return b.toString(); }
  public String[] split(String re) { return split(re, 0); }
  public String[] split(String re, int lim) { // séparateur littéral d'un caractère : chemin rapide
    char c = 0; if (re.length() == 1 && ".$|()[{^?*+\\".indexOf(c = re.charAt(0)) < 0 || re.length() == 2 && re.charAt(0) == '\\' && !Character.isLetterOrDigit(c = re.charAt(1))) {
      ArrayList<String> l = new ArrayList<>(); int st = 0, i; while ((lim <= 0 || l.size() < lim - 1) && (i = indexOf(c, st)) >= 0) { l.add(substring(st, i)); st = i + 1; } if (st == 0) return new String[] { this }; l.add(substring(st, value.length)); if (lim == 0) while (l.size() > 0 && l.get(l.size() - 1).isEmpty()) l.remove(l.size() - 1); return l.toArray(new String[0]); }
    return java.util.regex.Pattern.compile(re).split(this, lim); }
  public boolean matches(String re) { return java.util.regex.Pattern.matches(re, this); } public String replaceAll(String re, String r) { return java.util.regex.Pattern.compile(re).matcher(this).replaceAll(r); } public String replaceFirst(String re, String r) { return java.util.regex.Pattern.compile(re).matcher(this).replaceFirst(r); }
  public String(byte[] b, java.nio.charset.Charset c) { value = c.isUtf8() ? new String(b).value : c.toChars(b, 0, b.length); } public String(byte[] b, int o, int n) { this(Arrays.copyOfRange(b, o, o + n)); } public String(byte[] b, int o, int n, java.nio.charset.Charset c) { value = c.isUtf8() ? new String(b, o, n).value : c.toChars(b, o, n); } public byte[] getBytes(java.nio.charset.Charset c) { return c.isUtf8() ? getBytes() : c.toBytes(value); }
  public int lastIndexOf(int c, int f) { char[] v = value; for (int i = Math.min(f, v.length - 1); i >= 0; i--) if (v[i] == c) return i; return -1; } public static String copyValueOf(char[] c) { return new String(c); } public static String valueOf(char[] c, int o, int n) { return new String(c, o, n); } public String stripLeading() { int a = 0; while (a < value.length && Character.isWhitespace(value[a])) a++; return substring(a); } public String stripTrailing() { int b = value.length; while (b > 0 && Character.isWhitespace(value[b - 1])) b--; return substring(0, b); } public boolean regionMatches(int a, String o, int b, int n) { return a >= 0 && b >= 0 && a + n <= value.length && b + n <= o.value.length && startsWith(o.substring(b, b + n), a); }
  public java.util.stream.Stream<String> lines() { ArrayList<String> l = new ArrayList<>(); int a = 0, i; while ((i = indexOf('\n', a)) >= 0) { l.add(substring(a, i > a && value[i - 1] == '\r' ? i - 1 : i)); a = i + 1; } if (a < value.length) l.add(substring(a)); return l.stream(); }
  public byte[] getBytes() { byte[] b = new byte[value.length * 3]; int n = 0; for (int i = 0; i < value.length; i++) { int c = value[i]; if (c < 128) b[n++] = (byte) c; else if (c < 2048) { b[n++] = (byte) (192 | c >> 6); b[n++] = (byte) (128 | c & 63); } else if (c >= 0xD800 && c < 0xDC00 && i + 1 < value.length) { c = codePointAt(i++); b[n++] = (byte) (240 | c >> 18); b[n++] = (byte) (128 | c >> 12 & 63); b[n++] = (byte) (128 | c >> 6 & 63); b[n++] = (byte) (128 | c & 63); } else { b[n++] = (byte) (224 | c >> 12); b[n++] = (byte) (128 | c >> 6 & 63); b[n++] = (byte) (128 | c & 63); } } return Arrays.copyOf(b, n); }
  public static String valueOf(Object o) { return o == null ? "null" : o.toString(); } public static String valueOf(char[] c) { return new String(c); }
  public static String valueOf(int i) { return Integer.toString(i); } public static String valueOf(long i) { return Long.toString(i); } public static String valueOf(double i) { return Double.toString(i); } public static String valueOf(float i) { return Float.toString(i); }
  public static String valueOf(boolean b) { return b ? "true" : "false"; } public static String valueOf(char c) { return new String(new char[] { c }, true); }
  public static String join(CharSequence s, CharSequence... a) { return join(s, Arrays.asList(a)); }
  public static String join(CharSequence s, Iterable<? extends CharSequence> a) { StringBuilder b = new StringBuilder(); boolean f = true; for (CharSequence c : a) { if (!f) b.append(s); f = false; b.append(c); } return b.toString(); }
  public String formatted(Object... a) { return format(this, a); }
  public static String format(Locale l, String f, Object... a) { return format(f, a); }
  public static String format(String f, Object... a) {
    StringBuilder b = new StringBuilder(); int n = f.length(), k = 0;
    for (int i = 0; i < n; i++) { char c = f.charAt(i); if (c != '%') { b.append(c); continue; }
      int s0 = i++; boolean left = false, zero = false, plus = false, comma = false, sp = false, par = false; int w = 0, p = -1, arg = -1;
      int j = i, x = 0; while (j < n && f.charAt(j) >= '0' && f.charAt(j) <= '9') x = x * 10 + f.charAt(j++) - '0'; if (j < n && f.charAt(j) == '$') { arg = x - 1; i = j + 1; }
      for (; i < n; i++) { c = f.charAt(i); if (c == '-') left = true; else if (c == '0') zero = true; else if (c == '+') plus = true; else if (c == ',') comma = true; else if (c == ' ') sp = true; else if (c == '(') par = true; else break; }
      while (i < n && (c = f.charAt(i)) >= '0' && c <= '9') { w = w * 10 + c - '0'; i++; }
      if (i < n && c == '.') { p = 0; i++; while (i < n && (c = f.charAt(i)) >= '0' && c <= '9') { p = p * 10 + c - '0'; i++; } }
      if (i >= n) throw new UnknownFormatConversionException("%"); c = f.charAt(i); String r;
      if (c == 'n') { b.append('\n'); continue; } if (c == '%') r = "%"; else {
        if (arg < 0) arg = k++; if (arg >= a.length) throw new MissingFormatArgumentException(f.substring(s0, i + 1)); Object v = a[arg];
        switch (c) {
          case 'd' -> { if (v == null) r = "null"; else { if (!(v instanceof Integer || v instanceof Long || v instanceof Short || v instanceof Byte || v instanceof java.math.BigInteger)) throw new IllegalFormatConversionException(c, v.getClass()); r = sign(v.toString(), plus, comma, zero, sp, par, w); } }
          case 'f' -> { if (v == null) r = "null"; else if (v instanceof java.math.BigDecimal q) r = sign(q.setScale(p < 0 ? 6 : p, java.math.RoundingMode.HALF_UP).toPlainString(), plus, comma, zero, sp, par, w); else { if (!(v instanceof Double || v instanceof Float)) throw new IllegalFormatConversionException(c, v.getClass()); double d = v instanceof Float ? Double.parseDouble(v.toString()) : (Double) v; if (Double.isNaN(d) || Double.isInfinite(d)) r = d + ""; else r = sign(Double.fixed(d, p < 0 ? 6 : p), plus, comma, zero, sp, par, w); } }
          case 'e' -> { double d = ((Number) v).doubleValue(); int e = 0; double m = Math.abs(d); if (m != 0) { while (m >= 10) { m /= 10; e++; } while (m < 1) { m *= 10; e--; } } r = Double.fixed(m, p < 0 ? 6 : p); if (r.startsWith("10")) { r = Double.fixed(1, p < 0 ? 6 : p); e++; } r = sign((d < 0 ? "-" : "") + r + (e < 0 ? "e-" : "e+") + (Math.abs(e) < 10 ? "0" : "") + Math.abs(e), plus, false, zero, sp, par, w); }
          case 'x', 'X', 'o' -> { r = v == null ? "null" : c == 'o' ? (v instanceof Long z ? Long.toString(z, 8) : Integer.toOctalString(((Number) v).intValue())) : v instanceof Long z ? Long.toHexString(z) : v instanceof Byte z ? Integer.toHexString(z & 255) : Integer.toHexString(((Number) v).intValue()); if (zero) while (r.length() < w) r = "0" + r; if (c == 'X') r = r.toUpperCase(); }
          case 'c' -> r = v == null ? "null" : v instanceof Integer z ? "" + (char) (int) z : v.toString();
          case 'b' -> r = v == null ? "false" : v instanceof Boolean ? v.toString() : "true";
          case 's', 'S' -> { r = valueOf(v); if (p >= 0 && p < r.length()) r = r.substring(0, p); if (c == 'S') r = r.toUpperCase(); }
          case 'h' -> r = Integer.toHexString(v.hashCode());
          default -> throw new UnknownFormatConversionException("" + c);
        } }
      int pad = w - r.length(); if (!left) while (pad-- > 0) b.append(' '); b.append(r); if (left) while (pad-- > 0) b.append(' '); }
    return b.toString(); }
  private static String sign(String s, boolean plus, boolean comma, boolean zero, boolean sp, boolean par, int w) {
    boolean neg = s.charAt(0) == '-'; if (neg) s = s.substring(1);
    if (comma) { int d = s.indexOf('.'); if (d < 0) d = s.length(); StringBuilder b = new StringBuilder(); for (int i = 0; i < s.length(); i++) { if (i > 0 && i < d && (d - i) % 3 == 0) b.append(','); b.append(s.charAt(i)); } s = b.toString(); }
    String q = neg ? par ? "(" : "-" : plus ? "+" : sp ? " " : ""; if (neg && par) s += ")"; if (zero) while (s.length() + q.length() < w) s = "0" + s; return q + s; }
  public String(byte[] b, String c) throws java.io.UnsupportedEncodingException { this(b, named(c)); } public String(byte[] b, int o, int n, String c) throws java.io.UnsupportedEncodingException { this(b, o, n, named(c)); } public String(int[] c, int o, int n) { StringBuilder b = new StringBuilder(n); for (int i = o; i < o + n; i++) b.appendCodePoint(c[i]); value = b.toString().value; } public String(StringBuilder b) { value = b.toString().value; } public String(StringBuffer b) { value = b.toString().value; } public String(byte[] b, int hi, int o, int n) { value = new char[n]; for (int i = 0; i < n; i++) value[i] = (char) (hi << 8 | b[o + i] & 255); }
  private static java.nio.charset.Charset named(String c) throws java.io.UnsupportedEncodingException { try { return java.nio.charset.Charset.forName(c); } catch (IllegalArgumentException e) { throw new java.io.UnsupportedEncodingException(c); } } public byte[] getBytes(String c) throws java.io.UnsupportedEncodingException { return getBytes(named(c)); }
  public void getChars(int a, int b, char[] d, int o) { if (a < 0 || a > b || b > value.length) throw new StringIndexOutOfBoundsException("begin " + a + ", end " + b + ", length " + value.length); System.arraycopy(value, a, d, o, b - a); } public int lastIndexOf(String s, int f) { for (int i = Math.min(f, value.length - s.value.length); i >= 0; i--) if (startsWith(s, i)) return i; return -1; } public int indexOf(int c, int a, int b) { for (int i = Math.max(a, 0); i < Math.min(b, value.length); i++) if (value[i] == c) return i; return -1; }
  public boolean regionMatches(boolean ic, int a, String o, int b, int n) { if (a < 0 || b < 0 || a > (long) value.length - n || b > (long) o.value.length - n) return false; for (int i = 0; i < n; i++) { char x = value[a + i], y = o.value[b + i]; if (x != y && !(ic && Character.toLowerCase(Character.toUpperCase(x)) == Character.toLowerCase(Character.toUpperCase(y)))) return false; } return true; }
  public String toLowerCase(Locale l) { return toLowerCase(); } public String toUpperCase(Locale l) { return toUpperCase(); } public int codePointCount(int a, int b) { return Character.codePointCount(this, a, b); } public int codePointBefore(int i) { return Character.codePointBefore(this, i); } public java.util.stream.IntStream codePoints() { int[] c = new int[value.length]; int n = 0; for (int i = 0; i < value.length; i += Character.charCount(c[n++])) c[n] = codePointAt(i); return java.util.Arrays.stream(Arrays.copyOf(c, n)); }
  public int offsetByCodePoints(int i, int k) { for (; k > 0; k--) i += Character.charCount(codePointAt(i)); for (; k < 0; k++) i -= Character.charCount(codePointBefore(i)); return i; }
public int indexOf(String s, int from, int to) { int i = indexOf(s, from); return i >= 0 && i + s.length() <= to ? i : -1; } public boolean contentEquals(StringBuffer b) { return equals(b.toString()); } public static String copyValueOf(char[] c, int o, int n) { return new String(c, o, n); } public <R> R transform(java.util.function.Function<? super String, ? extends R> f) { return f.apply(this); } public String indent(int n) { if (isEmpty()) return ""; StringBuilder b = new StringBuilder(); for (String l : lines().toList()) { int k = 0; while (k < -n && k < l.length() && Character.isWhitespace(l.charAt(k))) k++; b.append(" ".repeat(Math.max(0, n))).append(l, k, l.length()).append('\n'); } return b.toString(); }
  public String stripIndent() { String[] l = split("\\R", -1); int m = Integer.MAX_VALUE; for (int i = 0; i < l.length; i++) if (!l[i].isBlank() || i == l.length - 1) { int k = 0; while (k < l[i].length() && Character.isWhitespace(l[i].charAt(k))) k++; m = Math.min(m, k); } StringBuilder b = new StringBuilder(); for (int i = 0; i < l.length; i++) b.append(i > 0 ? "\n" : "").append(l[i].isBlank() ? "" : l[i].substring(m).stripTrailing()); return b.toString(); } public String translateEscapes() { StringBuilder b = new StringBuilder(); for (int i = 0; i < length(); i++) { char c = charAt(i); if (c != '\\') { b.append(c); continue; } c = ++i < length() ? charAt(i) : 0; int k = "bfnrst\"'\\\n".indexOf(c); if (c >= '0' && c <= '7') { int v = c - '0', m = c <= '3' ? 2 : 1; while (m-- > 0 && i + 1 < length() && charAt(i + 1) >= '0' && charAt(i + 1) <= '7') v = v * 8 + charAt(++i) - '0'; b.append((char) v); } else if (k < 0) throw new IllegalArgumentException(String.format("Invalid escape sequence: \\%c \\\\u%04X", c, (int) c)); else if (k < 9) b.append("\b\f\n\r \t\"'\\".charAt(k)); } return b.toString(); }
}
