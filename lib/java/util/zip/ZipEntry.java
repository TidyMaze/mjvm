package java.util.zip;
public class ZipEntry { public static final int STORED = 0, DEFLATED = 8; private final String n; long size = -1; public ZipEntry(String n) { this.n = n; } public String getName() { return n; } public boolean isDirectory() { return n.endsWith("/"); } public long getSize() { return size; } public void setSize(long s) { size = s; } public String toString() { return n; } }
