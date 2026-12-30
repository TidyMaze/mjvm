package java.text;
public class FieldPosition { private final int f; private int b, e; public FieldPosition(int f) { this.f = f; } public int getField() { return f; } public int getBeginIndex() { return b; } public int getEndIndex() { return e; } public void setBeginIndex(int i) { b = i; } public void setEndIndex(int i) { e = i; } }
