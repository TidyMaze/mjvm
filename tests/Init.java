import java.util.*;
public class Init {
  static class P { static { System.out.println("P init"); } static int x = f("P.x", 3); } static class Q extends P { static final int K = 5; static int y = f("Q.y", x + 1); static { System.out.println("Q init"); } } static class Bad { static int z = 1 / Integer.parseInt("0"); } static int f(String s, int v) { System.out.println(s); return v; } interface I { int J = f("I.J", 9); }
  static class Heavy { static long h; static { for (int i = 0; i < 3000000; i++) h += i ^ (h >> 3); } }
  static class MyEx extends Exception { int code; MyEx(int c) { super("code " + c); code = c; } } static void th(int n) throws MyEx { if (n == 0) throw new MyEx(7); try { th(n - 1); } finally { System.out.print(n); } }
  static class A { A() { System.out.println("A() " + name()); } String name() { return "A"; } } static class B extends A { String n = "init"; String name() { return "B:" + n; } }
  public static void main(String[] a) { System.out.println(Q.K); System.out.println(Q.y); System.out.println(I.J); System.out.println(Heavy.h); try { System.out.println(Bad.z); } catch (ExceptionInInitializerError e) { System.out.println("EIIE " + e.getCause()); } try { System.out.println(Bad.z); } catch (NoClassDefFoundError e) { System.out.println("NCDFE"); } try { th(5); } catch (MyEx e) { System.out.println(e.getMessage() + e.code); } System.out.println(new B().name()); Object o = new Object() { int k = 4; public String toString() { return "anon" + k; } }; System.out.println(o); throw new IllegalStateException("fin", new RuntimeException("cause")); }
}
