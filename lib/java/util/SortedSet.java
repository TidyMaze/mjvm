package java.util;
public interface SortedSet<E> extends Set<E>, SequencedCollection<E> { E first(); E last(); SortedSet<E> headSet(E e); SortedSet<E> tailSet(E e); SortedSet<E> subSet(E a, E b); default E getFirst() { return first(); } default E getLast() { return last(); } }
