package java.time.format;
public enum TextStyle { FULL, FULL_STANDALONE, SHORT, SHORT_STANDALONE, NARROW, NARROW_STANDALONE; public static String mjvm(String s, TextStyle t) { return t.ordinal() > 3 ? s.substring(0, 1) : s.charAt(0) + s.substring(1, t.ordinal() > 1 ? 3 : s.length()).toLowerCase(); } }
