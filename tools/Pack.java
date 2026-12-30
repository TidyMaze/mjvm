import java.io.*; import java.nio.file.*; import java.util.*; import java.util.zip.Deflater;
/** Packs .class files, compressed in groups (see src/zip.rs): java Pack.java directory output.bin [list of classes to put first] */
public class Pack {
  static final int GROUP = 1 << 17;
  public static void main(String[] a) throws Exception {
    Path root = Path.of(a[0]); Set<String> names = new LinkedHashSet<>(), all = new TreeSet<>();
    try (var s = Files.walk(root)) { s.filter(x -> x.toString().endsWith(".class")).forEach(p -> all.add(root.relativize(p).toString().replace('\\', '/').replaceAll("\\.class$", ""))); }
    if (a.length > 2) for (String s : Files.readAllLines(Path.of(a[2]))) if (all.contains(s)) names.add(s);
    names.addAll(all);
    var index = new ByteArrayOutputStream(); var d = new DataOutputStream(index); var groups = new ByteArrayOutputStream(); var group = new LinkedHashMap<String, Integer>(); var bytes = new ByteArrayOutputStream(); int left = names.size();
    for (String n : names) {
      byte[] c = Files.readAllBytes(root.resolve(n + ".class")); group.put(n, c.length); bytes.write(c); left--;
      if (bytes.size() < GROUP && left > 0) continue;
      byte[] z = pack(bytes.toByteArray()); groups.write(z); d.writeShort(group.size()); for (var e : group.entrySet()) { d.writeUTF(e.getKey()); d.writeInt(e.getValue()); } d.writeInt(z.length); group.clear(); bytes.reset();
    }
    byte[] z = pack(index.toByteArray());
    try (var out = new DataOutputStream(new FileOutputStream(a[1]))) { out.writeInt(index.size()); out.writeInt(z.length); out.write(z); groups.writeTo(out); }
    System.out.println(a[1] + ": " + Files.size(Path.of(a[1])) / 1024 + " KB");
  }
  /** Compressed, or as is when that is not smaller. */
  static byte[] pack(byte[] b) { byte[] z = new byte[b.length + 64]; var f = new Deflater(9, true); f.setInput(b); f.finish(); int k = f.deflate(z); return f.finished() && k < b.length ? Arrays.copyOf(z, k) : b; }
}
