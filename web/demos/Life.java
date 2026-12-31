/** Conway's Game of Life, animated with Thread.sleep. */
public class Life {
    static final int W = 56, H = 22;

    public static void main(String[] args) throws InterruptedException {
        boolean[][] grid = new boolean[H][W];
        var random = new java.util.Random(7);
        for (boolean[] row : grid)
            for (int x = 0; x < W; x++) row[x] = random.nextInt(4) == 0;

        for (int generation = 1; generation <= 150; generation++) {
            var sb = new StringBuilder("\f"); // clears the screen
            for (boolean[] row : grid) {
                for (boolean alive : row) sb.append(alive ? '█' : '·');
                sb.append('\n');
            }
            System.out.print(sb.append("generation ").append(generation).append('\n'));
            grid = next(grid);
            Thread.sleep(70);
        }
    }

    static boolean[][] next(boolean[][] grid) {
        boolean[][] r = new boolean[H][W];
        for (int y = 0; y < H; y++)
            for (int x = 0; x < W; x++) {
                int n = 0;
                for (int dy = -1; dy <= 1; dy++)
                    for (int dx = -1; dx <= 1; dx++)
                        if ((dx | dy) != 0 && grid[(y + dy + H) % H][(x + dx + W) % W]) n++;
                r[y][x] = n == 3 || n == 2 && grid[y][x];
            }
        return r;
    }
}
