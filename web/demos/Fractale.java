/** Mandelbrot : du calcul flottant pur. */
public class Fractale {
    public static void main(String[] args) {
        String tons = " .:-=+*#%@";
        for (int ligne = 0; ligne < 24; ligne++) {
            var sb = new StringBuilder();
            for (int col = 0; col < 58; col++) {
                double cr = col / 20.0 - 2.15, ci = ligne / 10.0 - 1.15;
                double a = 0, b = 0;
                int i = 0;
                for (; i < 5000 && a * a + b * b < 4; i++) {
                    double t = a * a - b * b + cr;
                    b = 2 * a * b + ci;
                    a = t;
                }
                sb.append(i == 5000 ? '@' : tons.charAt(i % 9));
            }
            System.out.println(sb);
        }
    }
}
