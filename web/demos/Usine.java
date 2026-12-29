import java.util.concurrent.*;

/** Threads : 2 producteurs, 3 ouvriers, une file bornée. */
public class Usine {
    public static void main(String[] args) throws Exception {
        BlockingQueue<Integer> file = new ArrayBlockingQueue<>(4);
        var fini = new CountDownLatch(12);

        for (int p = 0; p < 2; p++) {
            int base = p * 100;
            new Thread(() -> {
                try {
                    for (int i = 1; i <= 6; i++) {
                        file.put(base + i);
                        System.out.println("  + pièce " + (base + i) + "   file " + file);
                        Thread.sleep(60);
                    }
                } catch (InterruptedException e) { }
            }).start();
        }
        for (int o = 1; o <= 3; o++) {
            Thread t = new Thread(() -> {
                try {
                    while (true) {
                        int piece = file.take();
                        Thread.sleep(150);
                        System.out.println(Thread.currentThread().getName() + " a fini " + piece);
                        fini.countDown();
                    }
                } catch (InterruptedException e) { }
            }, "ouvrier-" + o);
            t.setDaemon(true);
            t.start();
        }
        fini.await();
        System.out.println("Tout est fabriqué.");
    }
}
