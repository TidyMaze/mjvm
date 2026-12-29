package java.util;
public class LinkedHashSet<E> extends HashSet<E> implements SequencedCollection<E> { public LinkedHashSet() { super(new LinkedHashMap<>()); } public LinkedHashSet(int c) { this(); } public LinkedHashSet(Collection<? extends E> c) { this(); addAll(c); } public E getLast() { return ((LinkedHashMap<E, Object>) m).lastEntry().getKey(); } }
