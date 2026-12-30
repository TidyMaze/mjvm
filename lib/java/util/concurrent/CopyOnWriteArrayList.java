package java.util.concurrent;
import java.util.*;
public class CopyOnWriteArrayList<E> extends AbstractList<E> { private volatile ArrayList<E> l = new ArrayList<>(); public int size() { return l.size(); } public E get(int i) { return l.get(i); } public synchronized void add(int i, E e) { ArrayList<E> n = new ArrayList<>(l); n.add(i, e); l = n; } public synchronized E remove(int i) { ArrayList<E> n = new ArrayList<>(l); E o = n.remove(i); l = n; return o; } public synchronized E set(int i, E e) { ArrayList<E> n = new ArrayList<>(l); E o = n.set(i, e); l = n; return o; } public Iterator<E> iterator() { return l.iterator(); }
  public CopyOnWriteArrayList() {} public CopyOnWriteArrayList(Collection<? extends E> c) { l.addAll(c); } public CopyOnWriteArrayList(E[] a) { l.addAll(Arrays.asList(a)); } public synchronized boolean addIfAbsent(E e) { return !contains(e) && add(e); }
}
