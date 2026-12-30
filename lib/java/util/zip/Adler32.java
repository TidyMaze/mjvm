package java.util.zip;
public class Adler32 implements Checksum { private int a = 1, b; public void update(int x) { a = (a + (x & 255)) % 65521; b = (b + a) % 65521; } public void update(byte[] x, int o, int n) { for (int i = o; i < o + n; i++) update(x[i]); } public long getValue() { return (long) b << 16 | a; } public void reset() { a = 1; b = 0; } }
