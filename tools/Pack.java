import java.io.*; import java.nio.file.*; import java.util.*; import java.util.zip.Deflater;
/** Packs .class files, compressed in groups (see src/zip.rs): java Pack.java directory output.bin [list of classes to put first] */
public class Pack {
  static final int GROUP = 1 << 17;
  public static void main(String[] a) throws Exception {
    Path root = Path.of(a[0]); Set<String> names = new LinkedHashSet<>(), all = new TreeSet<>();
    try (var s = Files.walk(root)) { s.filter(x -> x.toString().endsWith(".class")).forEach(p -> all.add(root.relativize(p).toString().replace('\\', '/').replaceAll("\\.class$", ""))); }
    if (a.length > 2) for (String s : Files.readAllLines(Path.of(a[2]))) if (all.contains(s)) names.add(s);
    names.addAll(all);
    var out = new ByteArrayOutputStream(); var d = new DataOutputStream(out); var group = new ArrayList<String>(); var bytes = new ByteArrayOutputStream(); int left = names.size();
    var sizes = new ArrayList<Integer>();
    for (String n : names) {
      byte[] c = Files.readAllBytes(root.resolve(n + ".class")); group.add(n); sizes.add(c.length); bytes.write(c); left--;
      if (bytes.size() < GROUP && left > 0) continue;
      d.writeShort(group.size()); for (int i = 0; i < group.size(); i++) { d.writeUTF(group.get(i)); d.writeInt(sizes.get(i)); }
      byte[] b = bytes.toByteArray(), z = new byte[b.length + 64]; var f = new Deflater(9, true); f.setInput(b); f.finish(); int k = f.deflate(z); boolean ok = f.finished() && k < b.length;
      d.writeInt(ok ? k : b.length); d.write(ok ? z : b, 0, ok ? k : b.length); group.clear(); sizes.clear(); bytes.reset();
    }
    Files.write(Path.of(a[1]), out.toByteArray());
    System.out.println(a[1] + ": " + out.size() / 1024 + " KB");
  }
}
