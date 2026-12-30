package java.util;
public class Hashtable<K, V> extends HashMap<K, V> {
  public Hashtable() {} public Hashtable(int n) {} public Hashtable(int n, float f) {} public Hashtable(Map<? extends K, ? extends V> m) { putAll(m); } public Enumeration<K> keys() { return Collections.enumeration(keySet()); } public Enumeration<V> elements() { return Collections.enumeration(values()); } public boolean contains(Object v) { return containsValue(v); }
}
