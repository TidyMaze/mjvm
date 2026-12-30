package java.util;
public final class StringJoiner { private final String s, a, b; private StringBuilder x; public StringJoiner(CharSequence s) { this(s, "", ""); } public StringJoiner(CharSequence s, CharSequence a, CharSequence b) { this.s = s.toString(); this.a = a.toString(); this.b = b.toString(); } public StringJoiner add(CharSequence c) { if (x == null) x = new StringBuilder(); else x.append(s); x.append(c); return this; } private String none; public StringJoiner setEmptyValue(CharSequence c) { none = c.toString(); return this; } public String toString() { return x == null && none != null ? none : a + (x == null ? "" : x) + b; }
  public StringJoiner merge(StringJoiner o) { if (o.x != null) add(o.x.toString()); return this; } public int length() { return toString().length(); }
}
