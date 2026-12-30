package java.text;
public class ParsePosition { private int i, e = -1; public ParsePosition(int i) { this.i = i; } public int getIndex() { return i; } public void setIndex(int i) { this.i = i; } public int getErrorIndex() { return e; } public void setErrorIndex(int i) { e = i; } }
