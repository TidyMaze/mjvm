package java.util;
public class EnumMap<K extends Enum<K>, V> extends TreeMap<K, V> { public EnumMap(Class<K> c) {} public EnumMap(Map<K, ? extends V> m) { putAll(m); } public V put(K k, V v) { return super.put(Objects.requireNonNull(k), v); } public V get(Object k) { return k == null ? null : super.get(k); } public boolean containsKey(Object k) { return k != null && super.containsKey(k); } public V remove(Object k) { return k == null ? null : super.remove(k); }
public EnumMap<K, V> clone() { return (EnumMap<K, V>) super.clone(); }
}
