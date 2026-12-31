import java.util.*;
import java.util.function.*;

/** Small objects that never leave a method: compiled code does without them, but must rebuild them when it stops. */
public class Scalar {
  record P(int x, int y) { P plus(P o) { return new P(x + o.x, y + o.y); } int dot(P o) { return x * o.x + y * o.y; } }
  static class Base { long l = 7; byte b; } static class All extends Base { char c; short s; boolean z; float f; double d; Object o; int i; }
  static class Node { Node next; int v; Node(int v, Node n) { this.v = v; next = n; } }
  record Pair(Object a, Object b) {}
  interface Shape { int area(); } record Sq(int a) implements Shape { public int area() { return a * a; } } record Re(int a, int b) implements Shape { public int area() { return a * b; } }
  static class Late { static int v = 5; }
  static Object sink; static int[] TABLE = new int[64];

  static int points(int n, int by) { int s = 0; for (int i = 0; i < n; i++) { P p = new P(i, i + 1), q = new P(3, i); P r = p.plus(q).plus(p); s += r.dot(q) / (by == 0 ? n - 1 - i : by); } return s; }
  static String narrow(int v) { All a = new All(); a.b = (byte) v; a.c = (char) v; a.s = (short) v; a.z = (v & 1) != 0; a.f = v / 3f; a.d = v / 7d; a.i = v; a.l += v; a.o = v % 1000 == 999 ? "x" : null; int k = v % 5000 == 4999 ? 64 : v & 63; try { TABLE[k]++; } catch (ArrayIndexOutOfBoundsException e) { return a.b + " " + (int) a.c + " " + a.s + " " + a.z + " " + a.f + " " + a.d + " " + a.i + " " + a.l + " " + a.o; } return a.o == null ? null : a.o + "" + a.i; }
  static int nested(int i) { Node a = new Node(i, null), b = new Node(i + 1, a), c = new Node(i + 2, b); int r = c.next.next.v + c.next.v * 2 + c.v; if (i % 3000 == 2999) { sink = c; r += 1000 / (i - i); } return r; }
  static int cycle(int i) { Node a = new Node(i, null), b = new Node(i + 1, a); a.next = b; int d = 10 / (i % 4000 == 3999 ? 0 : 1); return a.next.next.v + b.next.next.v + d; }
  static int boxes(int i) { Integer a = i, b = i + 1; Long c = (long) i; Object o = a; int r = a + b + (int) (long) c; if (o instanceof Integer k) r += k; if (o instanceof String) r = -1; if (i % 2000 == 1999) { sink = o; r += o == sink ? 1 : 2; r += Integer.valueOf(i % 100) == Integer.valueOf(i % 100) ? 10 : 20; } return r; }
  static boolean same(int i) { Integer a = i & 127; TABLE[i % 3000 == 2999 ? -1 : 0]++; return a == Integer.valueOf(i & 127); }
  static int arrays(int i) { int[] a = { i, i + 1, i + 2 }; Object[] o = { i, "s", a }; byte[] b = { (byte) i, (byte) (i >> 3) }; int k = i % 4000 == 3999 ? 3 : 2; int r = a[0] + a[1] * a.length + b[1] + o.length + ((Integer) o[0]) + ((int[]) o[2])[1]; return r + a[k]; }
  static int lambda(int i, int d) { IntUnaryOperator f = x -> x * i + d; IntBinaryOperator g = (x, y) -> f.applyAsInt(x) / y; return g.applyAsInt(i, i % 5000 == 4999 ? 0 : 3); }
  static int shape(int i) { Shape s = (i & 1) == 0 ? new Sq(i) : new Re(i, 2); Shape t = new Sq(3); return s.area() + t.area(); }
  static int loop(int n) { P acc = new P(0, 0); int[] count = new int[2]; for (int i = 0; i < n; i++) { acc = new P(acc.x + i, acc.y ^ i); count[i & 1] += acc.x; } return acc.x + acc.y + count[0] - count[1]; }
  static int two(int n) { Node last = null; int s = 0; for (int i = 0; i < n; i++) { Node c = new Node(i, null); if (last != null) s += last.v * c.v; last = c; } return s; }
  static int caught(int i) { P p = new P(i, 4); int[] h = { i }; try { P q = p.plus(new P(1, i % 3000 == 2999 ? -4 : 1)); h[0]++; return 100 / q.y + q.x; } catch (ArithmeticException e) { return p.x + p.y + h[0]; } finally { h[0] = 3; TABLE[1] += h[0] + p.y; } }
  static int late(int i, boolean go) { P p = new P(i, i * 2); Pair q = new Pair(p, i); if (go) return Late.v + p.x + ((P) q.a).y + (Integer) q.b; return p.y + (Integer) q.b; }
  static int cast(int i) { Object o = new P(i, 1); try { return ((P) o).x + (i % 3000 == 2999 ? ((String) o).length() : 0); } catch (ClassCastException e) { return -((P) o).x; } }
  static int locked(int i) { P p = new P(i, 1); synchronized (p) { return p.x + p.y; } }
  static int identity(int i) { P p = new P(i, 1), q = new P(i, 1); Object n = null; return (p == q ? 1 : 0) + (p == (Object) p ? 2 : 0) + (p != q ? 4 : 0) + (n == p ? 8 : 0) + (p.equals(q) ? 16 : 0); }
  static long sum(int n) { long s = 0; for (Iterator<Integer> it = new Iterator<>() { int i; public boolean hasNext() { return i < n; } public Integer next() { return i++; } }; it.hasNext(); ) s += it.next(); return s; }
  static long nestedLoops(int n) { long s = 0; for (int i = 0; i < n; i++) { long[] t = new long[3]; for (int j = 0; j < 5; j++) { t[j % 3] += i * j; P p = new P(i, j); s += p.x - p.y; } s += t[0] ^ t[1] ^ t[2]; } return s; }
  static int deep(int n, P p) { if (n == 0) return p.x / p.y; P q = new P(p.x + n, p.y); int r = deep(n - 1, q); return r + q.x; }
  static float floats(int i) { float[] f = { i, i / 2f }; double[] d = { f[1], -0.0, Double.NaN }; Double box = d[0]; Float g = f[0]; return (float) (f[0] + d[0] + 1 / d[1] + (d[2] != d[2] ? 1 : 0) + box) + g + (i % 3000 == 2999 ? f[i % 2 + 1] : 0); }

  static String tried(IntSupplier f) { try { return "" + f.getAsInt(); } catch (RuntimeException e) { return e.getClass().getSimpleName(); } }
  // Compiled code stops at a static field never read before, halfway through an instruction on a virtual object.
  static class Rare { static int a = 3, b = 5; static float c = 2.5f; static Object d = "d"; static P e = new P(1, 2); }
  static int rareElement(int i, boolean rare) { int[] y = {i + 1, rare ? i * Rare.a : i, 7}; return y[1] * 1000 + y[0] + y[2]; }
  static int rareBytes(int i, float f, boolean rare) { byte[] y = {(byte) (int) (rare ? f * Rare.c : f), 1}; y[1] = (byte) (i + 1); return y[1] * 1000 + y[0]; }
  static String rareReference(int i, boolean rare) { Object[] y = {"x", rare ? Rare.d : "y", i > 5 ? "z" : "t"}; return "" + y[0] + y[1] + y[2]; }
  static int rareComparison(P other, int i, boolean rare) { P p = new P(i, 1); int extra = rare ? Rare.b : 0; return (p == other ? 1 : 2) + p.x + extra; }
  static int rareNested(int i, boolean rare) { P[] y = {new P(i, 2), rare ? Rare.e : new P(3, i)}; return y[0].x * 31 + y[1].x * 7 + y[1].y; }
  static void rare() {
    long h = 0; P other = new P(9, 9);
    for (int i = 0; i < 30000; i++) h = h * 31 + rareElement(i, false) + rareBytes(i, i, false) + rareReference(i, false).length() + rareComparison(other, i, false) + rareNested(i, false);
    System.out.println(h + " " + rareElement(11, true) + " " + rareBytes(12, 13, true) + " " + rareReference(14, true) + " " + rareComparison(other, 15, true) + " " + rareNested(16, true));
  }
  public static void main(String[] args) {
    rare();
    for (int round = 0; round < 3; round++) {
      int r = round; long h = 0; StringBuilder odd = new StringBuilder();
      System.out.println(tried(() -> points(20000, 0)) + " " + tried(() -> points(20000, 3)) + " " + loop(30000) + " " + two(30000) + " " + sum(30000) + " " + nestedLoops(20000));
      for (int i = 0; i < 20000; i++) {
        int k = i; String n = narrow(i); if (n != null && i % 5000 == 4999) odd.append(n).append('\n');
        h = h * 31 + tried(() -> nested(k)).hashCode(); h = h * 31 + tried(() -> cycle(k)).hashCode(); h = h * 31 + boxes(i); h = h * 31 + tried(() -> same(k) ? 1 : 0).hashCode(); h = h * 31 + tried(() -> arrays(k)).hashCode(); h = h * 31 + tried(() -> lambda(k, 5)).hashCode();
        h = h * 31 + shape(i); h = h * 31 + caught(i); h = h * 31 + late(i, r > 0 && i > 15000); h = h * 31 + cast(i); h = h * 31 + locked(i); h = h * 31 + identity(i); h = h * 31 + tried(() -> deep(5, new P(k, k % 2000 == 1999 ? 0 : 1))).hashCode(); h = h * 31 + tried(() -> Float.floatToIntBits(floats(k))).hashCode();
        if (i % 2999 == 0) odd.append(h).append(' ');
        if (sink instanceof Node c) { h += c.next.next.v; sink = null; }
      }
      System.out.println(h + "\n" + odd + Arrays.toString(TABLE).hashCode());
    }
  }
}
