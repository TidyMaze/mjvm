package java.util.concurrent;
import java.util.*;
public class CopyOnWriteArraySet<E> extends AbstractSet<E> { private HashSet<E> s = new LinkedHashSet<>(); public synchronized boolean add(E e) { return s.add(e); } public synchronized boolean remove(Object o) { return s.remove(o); } public synchronized boolean contains(Object o) { return s.contains(o); } public synchronized int size() { return s.size(); } public synchronized Iterator<E> iterator() { return new ArrayList<>(s).iterator(); }
public CopyOnWriteArraySet() {} public CopyOnWriteArraySet(Collection<? extends E> c) { addAll(c); }
}
