package java.util.concurrent;
import java.util.*;
public class ConcurrentLinkedDeque<E> extends ArrayDeque<E> { public synchronized void addFirst(E e) { super.addFirst(e); } public synchronized void addLast(E e) { super.addLast(e); } public synchronized E pollFirst() { return super.pollFirst(); } public synchronized E pollLast() { return super.pollLast(); }
public ConcurrentLinkedDeque() {} public ConcurrentLinkedDeque(Collection<? extends E> c) { addAll(c); }
}
