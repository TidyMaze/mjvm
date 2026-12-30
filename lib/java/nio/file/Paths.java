package java.nio.file;
public final class Paths { public static Path get(String a, String... b) { return Path.of(a, b); }
  public static Path get(java.net.URI u) { return Path.of(u); }
}
