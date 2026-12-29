/** Jeu de la vie, animé avec Thread.sleep. */
public class Vie {
    static final int L = 56, H = 22;

    public static void main(String[] args) throws InterruptedException {
        boolean[][] g = new boolean[H][L];
        var alea = new java.util.Random(7);
        for (boolean[] ligne : g)
            for (int x = 0; x < L; x++) ligne[x] = alea.nextInt(4) == 0;

        for (int tour = 1; tour <= 150; tour++) {
            var sb = new StringBuilder("\f"); // efface l'écran
            for (boolean[] ligne : g) {
                for (boolean vivant : ligne) sb.append(vivant ? '█' : '·');
                sb.append('\n');
            }
            System.out.print(sb.append("génération ").append(tour).append('\n'));
            g = suivant(g);
            Thread.sleep(70);
        }
    }

    static boolean[][] suivant(boolean[][] g) {
        boolean[][] r = new boolean[H][L];
        for (int y = 0; y < H; y++)
            for (int x = 0; x < L; x++) {
                int n = 0;
                for (int dy = -1; dy <= 1; dy++)
                    for (int dx = -1; dx <= 1; dx++)
                        if ((dx | dy) != 0 && g[(y + dy + H) % H][(x + dx + L) % L]) n++;
                r[y][x] = n == 3 || n == 2 && g[y][x];
            }
        return r;
    }
}
