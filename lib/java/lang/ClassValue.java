package java.lang;
import java.util.*;
/** Classes remember the last value read, which skips the lock and the map. */
public abstract class ClassValue<T> { private final Map<Class<?>, T> m = new HashMap<>(); protected abstract T computeValue(Class<?> c); public T get(Class<?> c) { return c.valueKey == this ? (T) c.value : find(c); } private synchronized T find(Class<?> c) { T t = m.get(c); if (t == null && !m.containsKey(c)) m.put(c, t = computeValue(c)); c.valueKey = null; c.value = t; c.valueKey = this; return t; } public synchronized void remove(Class<?> c) { m.remove(c); if (c.valueKey == this) c.valueKey = null; } }
