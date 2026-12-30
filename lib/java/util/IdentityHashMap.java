package java.util;
public class IdentityHashMap<K, V> extends AbstractMap<K, V> { static class R { Object o; R(Object o) { this.o = o; } public int hashCode() { return System.identityHashCode(o); } public boolean equals(Object x) { return x instanceof R r && r.o == o; } } private final HashMap<R, Entry<K, V>> m = new HashMap<>(); public V put(K k, V v) { Entry<K, V> e = m.put(new R(k), new SimpleEntry<>(k, v)); return e == null ? null : e.getValue(); } public V get(Object k) { Entry<K, V> e = m.get(new R(k)); return e == null ? null : e.getValue(); } public boolean containsKey(Object k) { return m.containsKey(new R(k)); } public V remove(Object k) { Entry<K, V> e = m.remove(new R(k)); return e == null ? null : e.getValue(); } public int size() { return m.size(); } public Set<Entry<K, V>> entrySet() { return new HashSet<>(m.values()); }
  public IdentityHashMap() {} public IdentityHashMap(int n) {}
public IdentityHashMap(Map<? extends K, ? extends V> m) { putAll(m); }
}
