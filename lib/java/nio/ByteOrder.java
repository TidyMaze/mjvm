package java.nio;
public final class ByteOrder { private final String n; private ByteOrder(String n) { this.n = n; } public static final ByteOrder BIG_ENDIAN = new ByteOrder("BIG_ENDIAN"), LITTLE_ENDIAN = new ByteOrder("LITTLE_ENDIAN"); public static ByteOrder nativeOrder() { return LITTLE_ENDIAN; } public String toString() { return n; } }
