package java.io;
import java.util.*;
public class File implements Comparable<File>, Serializable {
  public static final String separator = "/", pathSeparator = ":"; public static final char separatorChar = '/', pathSeparatorChar = ':'; private final String p;
  public File(String s) { while (s.length() > 1 && s.endsWith("/")) s = s.substring(0, s.length() - 1); while (s.contains("//")) s = s.replace("//", "/"); p = s; }
  public File(String d, String s) { this(d == null ? s : d + "/" + s); } public File(File d, String s) { this(d == null ? s : d.p + "/" + s); }
  public String getPath() { return p; } public String getName() { return p.substring(p.lastIndexOf('/') + 1); } public String getParent() { int i = p.lastIndexOf('/'); return i < 0 ? null : i == 0 ? p.length() == 1 ? null : "/" : p.substring(0, i); } public File getParentFile() { String s = getParent(); return s == null ? null : new File(s); }
  public boolean exists() { return FileIO.stat(p, 0) >= 0; } public boolean isDirectory() { return FileIO.stat(p, 1) == 1; } public boolean isFile() { return FileIO.stat(p, 1) == 0; } public boolean canRead() { return exists(); } public long length() { return Math.max(0, FileIO.stat(p, 0)); } public long lastModified() { return Math.max(0, FileIO.stat(p, 2)); }
  public boolean delete() { return FileIO.delete(p); } public boolean mkdir() { return FileIO.mkdir(p); } public boolean mkdirs() { if (exists()) return false; File d = getParentFile(); if (d != null && !d.exists()) d.mkdirs(); return mkdir(); } public boolean renameTo(File f) { return FileIO.rename(p, f.p); } public boolean createNewFile() throws IOException { if (exists()) return false; int f = FileIO.open(p, 3); if (f < 0) throw new IOException("No such file or directory"); FileIO.close(f); return true; }
  public String[] list() { return FileIO.list(p); } public File[] listFiles() { String[] a = list(); if (a == null) return null; File[] r = new File[a.length]; for (int i = 0; i < a.length; i++) r[i] = new File(this, a[i]); return r; }
  public java.nio.file.Path toPath() { return java.nio.file.Path.of(p); } public boolean isAbsolute() { return p.startsWith("/"); } public String toString() { return p; } public int compareTo(File f) { return p.compareTo(f.p); } public boolean equals(Object o) { return o instanceof File f && f.p.equals(p); } public int hashCode() { return p.hashCode() ^ 1234321; }
}
