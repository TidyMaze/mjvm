import com.sun.net.httpserver.HttpServer;
import java.net.InetSocketAddress;
import java.util.concurrent.Executors;

/** Small HTTP server: java Server.java, or javac then mjvm -cp . Server 8080 */
public class Server {
    public static void main(String[] args) throws Exception {
        int port = args.length > 0 ? Integer.parseInt(args[0]) : 8080;
        HttpServer s = HttpServer.create(new InetSocketAddress("localhost", port), 0);
        s.createContext("/", e -> {
            byte[] b = ("Hello " + e.getRequestURI().getPath() + "\n").getBytes();
            e.getResponseHeaders().set("Content-Type", "text/plain; charset=utf-8");
            e.sendResponseHeaders(200, b.length);
            try (var o = e.getResponseBody()) { o.write(b); }
        });
        s.createContext("/echo", e -> {
            e.sendResponseHeaders(200, 0);
            try (var o = e.getResponseBody()) { e.getRequestBody().transferTo(o); }
        });
        s.createContext("/slow", e -> {
            try { Thread.sleep(500); } catch (InterruptedException x) { }
            e.sendResponseHeaders(204, -1);
        });
        s.setExecutor(Executors.newFixedThreadPool(16));
        s.start();
        System.out.println("http://localhost:" + s.getAddress().getPort());
    }
}
