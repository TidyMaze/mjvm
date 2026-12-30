package java.time.format;
public class DateTimeParseException extends java.time.DateTimeException { private final String s; private final int at; public DateTimeParseException(String m, CharSequence s, int at) { super(m); this.s = s.toString(); this.at = at; } public String getParsedString() { return s; } public int getErrorIndex() { return at; } }
