package java.util;
public abstract class AbstractSet<E> extends AbstractCollection<E> implements Set<E> { public boolean equals(Object o) { return o == this || o instanceof Set<?> s && s.size() == size() && containsAll(s); } public int hashCode() { int h = 0; for (E e : this) h += Objects.hashCode(e); return h; } }
