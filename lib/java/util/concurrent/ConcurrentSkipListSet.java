package java.util.concurrent;
import java.util.*;
public class ConcurrentSkipListSet<E> extends TreeSet<E> { public ConcurrentSkipListSet() {} public ConcurrentSkipListSet(Comparator<? super E> c) { super(c); } public ConcurrentSkipListSet(Collection<? extends E> c) { addAll(c); } public synchronized boolean add(E e) { return super.add(e); } public synchronized boolean remove(Object o) { return super.remove(o); } public synchronized boolean contains(Object o) { return super.contains(o); } }
