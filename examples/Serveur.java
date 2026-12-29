import com.sun.net.httpserver.HttpServer;
import java.net.InetSocketAddress;
import java.util.concurrent.Executors;

/** Mini serveur HTTP : java Serveur.java, ou javac puis mjvm -cp . Serveur 8080 */
public class Serveur {
    public static void main(String[] args) throws Exception {
        int port = args.length > 0 ? Integer.parseInt(args[0]) : 8080;
        HttpServer s = HttpServer.create(new InetSocketAddress("localhost", port), 0);
        s.createContext("/", e -> {
            byte[] b = ("Bonjour " + e.getRequestURI().getPath() + "\n").getBytes();
            e.getResponseHeaders().set("Content-Type", "text/plain; charset=utf-8");
            e.sendResponseHeaders(200, b.length);
            try (var o = e.getResponseBody()) { o.write(b); }
        });
        s.createContext("/echo", e -> {
            e.sendResponseHeaders(200, 0);
            try (var o = e.getResponseBody()) { e.getRequestBody().transferTo(o); }
        });
        s.createContext("/lent", e -> {
            try { Thread.sleep(500); } catch (InterruptedException x) { }
            e.sendResponseHeaders(204, -1);
        });
        s.setExecutor(Executors.newFixedThreadPool(16));
        s.start();
        System.out.println("http://localhost:" + s.getAddress().getPort());
    }
}
