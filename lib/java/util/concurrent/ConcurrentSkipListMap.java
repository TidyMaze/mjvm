package java.util.concurrent;
import java.util.*;
/** A TreeMap: threads only switch at jumps and calls of a time slice, so callers still need to synchronize compound updates. */
public class ConcurrentSkipListMap<K, V> extends TreeMap<K, V> implements ConcurrentNavigableMap<K, V> { public ConcurrentSkipListMap() {} public ConcurrentSkipListMap(Comparator<? super K> c) { super(c); } public ConcurrentSkipListMap(Map<? extends K, ? extends V> m) { super(m); } public synchronized V put(K k, V v) { return super.put(Objects.requireNonNull(k), Objects.requireNonNull(v)); } public synchronized V get(Object k) { return super.get(k); } public synchronized V remove(Object k) { return super.remove(k); } }
