package java.lang.ref;
public class ReferenceQueue<T> { public Reference<? extends T> poll() { return null; }
  public Reference<? extends T> remove() throws InterruptedException { return remove(0); } public Reference<? extends T> remove(long ms) throws InterruptedException { synchronized (this) { wait(ms); } return null; }
}
