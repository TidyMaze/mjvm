package java.io;
/** Natives for files and sockets. read/write: -1 is an error or the end, -2 means try again. */
public final class FileIO {
  public static native int open(String p, int mode); public static native void close(int fd); public static native int read(int fd, byte[] b, int o, int n); public static native int write(int fd, byte[] b, int o, int n);
  public static native long stat(String p, int what); public static native boolean delete(String p); public static native boolean mkdir(String p); public static native boolean rename(String a, String b); public static native String[] list(String p);
  public static native int listen(int port, boolean local); public static native int accept(int fd); public static native int connect(String host, int port); public static native int port(int fd);
}
