package java.lang;
import java.util.*;
public abstract class ClassValue<T> { private final Map<Class<?>, T> m = new HashMap<>(); protected abstract T computeValue(Class<?> c); public synchronized T get(Class<?> c) { T t = m.get(c); if (t == null && !m.containsKey(c)) m.put(c, t = computeValue(c)); return t; } public synchronized void remove(Class<?> c) { m.remove(c); } }
