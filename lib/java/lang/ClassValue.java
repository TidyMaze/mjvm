package java.lang;
import java.util.*;
/** Classes remember the last value read, which skips the lock and the map. */
public abstract class ClassValue<T> { private final Map<Class<?>, T> m = new HashMap<>(); protected abstract T computeValue(Class<?> c); public T get(Class<?> c) { Object[] a = c.lastValue; return a != null && a[0] == this ? (T) a[1] : find(c); } private synchronized T find(Class<?> c) { T t = m.get(c); if (t == null && !m.containsKey(c)) m.put(c, t = computeValue(c)); c.lastValue = new Object[] { this, t }; return t; } public synchronized void remove(Class<?> c) { m.remove(c); c.lastValue = null; } }
