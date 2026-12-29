import java.util.HashMap;

/** Mini banc d'essai : appels, boucles, objets. */
public class Vitesse {
    static int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }

    static int premiers(int max) {
        boolean[] raye = new boolean[max + 1];
        int n = 0;
        for (int i = 2; i <= max; i++) {
            if (raye[i]) continue;
            n++;
            for (long j = (long) i * i; j <= max; j += i) raye[(int) j] = true;
        }
        return n;
    }

    static int table() {
        var m = new HashMap<Integer, Integer>();
        for (int i = 0; i < 3_000_000; i++) m.merge(i % 1000, 1, Integer::sum);
        return m.get(7);
    }

    interface Essai { int lancer(); }

    static void mesure(String nom, Essai e) {
        long t = System.nanoTime();
        int r = e.lancer();
        System.out.printf("%-22s = %-9d %5d ms%n", nom, r, (System.nanoTime() - t) / 1_000_000);
    }

    public static void main(String[] args) {
        mesure("fib(34)", () -> fib(34));
        mesure("premiers < 5 000 000", () -> premiers(5_000_000));
        mesure("3 M de HashMap.merge", Vitesse::table);
    }
}
