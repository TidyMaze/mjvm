package java.nio.channels;
public interface SeekableByteChannel extends ByteChannel { long position() throws java.io.IOException; SeekableByteChannel position(long p) throws java.io.IOException; long size() throws java.io.IOException; SeekableByteChannel truncate(long n) throws java.io.IOException; }
