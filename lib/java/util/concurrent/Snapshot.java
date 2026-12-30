package java.util.concurrent;
import java.util.*;
/** Iterates over what a collection held at the start. */
final class Snapshot<E> implements Iterator<E> { private final Object[] a; private final Collection<E> c; private int i; private boolean removable; Snapshot(Collection<E> c, Object lock) { this.c = c; a = c.toArray(); } public boolean hasNext() { return i < a.length; } public E next() { if (i == a.length) throw new NoSuchElementException(); removable = true; return (E) a[i++]; } public void remove() { if (!removable) throw new IllegalStateException(); removable = false; c.remove(a[i - 1]); } }
