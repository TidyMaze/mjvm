package java.util.concurrent;
import java.util.*;
public class ConcurrentSkipListSet<E> extends TreeSet<E> { public ConcurrentSkipListSet() { super(new ConcurrentSkipListMap<E, Object>()); } public ConcurrentSkipListSet(Comparator<? super E> c) { super(new ConcurrentSkipListMap<E, Object>(c)); } public ConcurrentSkipListSet(Collection<? extends E> c) { this(); addAll(c); } }
