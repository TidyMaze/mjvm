package java.util.zip;
public interface Checksum { void update(int b); void update(byte[] b, int o, int n); default void update(byte[] b) { update(b, 0, b.length); } long getValue(); void reset(); }
