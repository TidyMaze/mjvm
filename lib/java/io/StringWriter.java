package java.io;
public class StringWriter extends Writer { private final StringBuffer b = new StringBuffer(); public void write(char[] c, int o, int n) { b.append(new String(c, o, n)); } public void write(int c) { b.append((char) c); } public void write(String s) { b.append(s); } public StringBuffer getBuffer() { return b; } public String toString() { return b.toString(); } public void flush() {} public void close() throws IOException {}
  public StringWriter() {} public StringWriter(int n) {} public StringWriter append(CharSequence s) { write(String.valueOf(s)); return this; } public StringWriter append(char c) { write(c); return this; }
}
