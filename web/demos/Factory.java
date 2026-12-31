import java.util.concurrent.*;

/** Threads: 2 producers, 3 workers, one bounded queue. */
public class Factory {
    public static void main(String[] args) throws Exception {
        BlockingQueue<Integer> queue = new ArrayBlockingQueue<>(4);
        var done = new CountDownLatch(12);

        for (int p = 0; p < 2; p++) {
            int base = p * 100;
            new Thread(() -> {
                try {
                    for (int i = 1; i <= 6; i++) {
                        queue.put(base + i);
                        System.out.println("  + part " + (base + i) + "   queue " + queue);
                        Thread.sleep(60);
                    }
                } catch (InterruptedException e) { }
            }).start();
        }
        for (int w = 1; w <= 3; w++) {
            Thread t = new Thread(() -> {
                try {
                    while (true) {
                        int part = queue.take();
                        Thread.sleep(150);
                        System.out.println(Thread.currentThread().getName() + " finished " + part);
                        done.countDown();
                    }
                } catch (InterruptedException e) { }
            }, "worker-" + w);
            t.setDaemon(true);
            t.start();
        }
        done.await();
        System.out.println("All parts are done.");
    }
}
