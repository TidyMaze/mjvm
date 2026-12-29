import java.util.*;
public class Gc {
  static class Node { Node l, r; int v; Node(int d) { v = d; if (d > 0) { l = new Node(d - 1); r = new Node(d - 1); } } int sum() { return v + (l == null ? 0 : l.sum() + r.sum()); } }
  public static void main(String[] a) {
    Node keep = new Node(16); long s = 0; for (int i = 0; i < 200; i++) s += new Node(12).sum(); System.out.println(s + " " + keep.sum());
    Map<String, List<Integer>> m = new HashMap<>(); for (int i = 0; i < 300000; i++) m.computeIfAbsent("k" + i % 1000, k -> new ArrayList<>()).add(i); long t = 0; for (var e : m.values()) for (int x : e) t += x; System.out.println(t);
    byte[][] bl = new byte[50][]; for (int i = 0; i < 5000; i++) { bl[i % 50] = new byte[100000]; bl[i % 50][99999] = (byte) i; } int q = 0; for (byte[] b : bl) q += b[99999]; System.out.println(q);
    StringBuilder sb = new StringBuilder(); for (int i = 0; i < 200000; i++) sb.append(i); System.out.println(sb.toString().hashCode()); List<int[]> hog = new ArrayList<>(); try { while (true) hog.add(new int[1 << 20]); } catch (OutOfMemoryError e) { hog = null; System.out.println("OOM"); } System.out.println(new int[1000].length);
    LinkedList<Object[]> chain = new LinkedList<>(); Object[] prev = null; for (int i = 0; i < 1000000; i++) { Object[] n = { prev, i }; prev = n; if (i % 1000 == 0) prev = null; } System.out.println(prev[1]);
  }
}
