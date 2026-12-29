package java.util;
public interface SequencedCollection<E> extends Collection<E> { default E getFirst() { return iterator().next(); } E getLast(); }
