import java.io.*; import java.nio.file.*; import java.util.*;
/** Packs .class files, compressed one by one: java Pack.java directory output.bin */
public class Pack {
  public static void main(String[] a) throws Exception {
    var b = new ByteArrayOutputStream(); var d = new DataOutputStream(b); Path r = Path.of(a[0]);
    try (var s = Files.walk(r)) { for (Path p : s.filter(x -> x.toString().endsWith(".class")).sorted().toList()) {
      String n = r.relativize(p).toString().replace('\\', '/'); byte[] c = Files.readAllBytes(p); d.writeUTF(n.substring(0, n.length() - 6)); byte[] z = new byte[c.length + 64]; var df = new java.util.zip.Deflater(9, true); df.setInput(c); df.finish(); int k = df.deflate(z); boolean ok = df.finished() && k < c.length; d.writeInt(ok ? k : c.length); d.writeInt(c.length); d.write(ok ? z : c, 0, ok ? k : c.length); } }
    byte[] x = b.toByteArray();
    Files.write(Path.of(a[1]), x);
    System.out.println(a[1] + ": " + x.length / 1024 + " KB");
  }
}
