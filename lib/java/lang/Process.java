package java.lang;
public abstract class Process { public abstract java.io.InputStream getInputStream(); public abstract java.io.OutputStream getOutputStream(); public abstract int waitFor() throws InterruptedException; public abstract int exitValue(); public abstract void destroy();
  public java.io.InputStream getErrorStream() { return getInputStream(); } public boolean isAlive() { return false; } public Process destroyForcibly() { destroy(); return this; } public boolean waitFor(long t, java.util.concurrent.TimeUnit u) throws InterruptedException { return true; }
}
