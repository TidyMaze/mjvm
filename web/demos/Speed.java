import java.util.HashMap;

/** Small benchmark: calls, loops, objects. */
public class Speed {
    static int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }

    static int primes(int max) {
        boolean[] composite = new boolean[max + 1];
        int n = 0;
        for (int i = 2; i <= max; i++) {
            if (composite[i]) continue;
            n++;
            for (long j = (long) i * i; j <= max; j += i) composite[(int) j] = true;
        }
        return n;
    }

    static int table() {
        var m = new HashMap<Integer, Integer>();
        for (int i = 0; i < 3_000_000; i++) m.merge(i % 1000, 1, Integer::sum);
        return m.get(7);
    }

    interface Task { int run(); }

    static void measure(String name, Task task) {
        long t = System.nanoTime();
        int r = task.run();
        System.out.printf("%-22s = %-9d %5d ms%n", name, r, (System.nanoTime() - t) / 1_000_000);
    }

    public static void main(String[] args) {
        measure("fib(34)", () -> fib(34));
        measure("primes < 5,000,000", () -> primes(5_000_000));
        measure("3 M HashMap.merge", Speed::table);
    }
}
