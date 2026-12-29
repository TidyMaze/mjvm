package java.lang;
public interface CharSequence { int length(); char charAt(int i); CharSequence subSequence(int a, int b); String toString(); default boolean isEmpty() { return length() == 0; }
  default java.util.stream.IntStream chars() { return java.util.stream.IntStream.range(0, length()).map(i -> charAt(i)); } }
