package java.util;
public abstract class AbstractQueue<E> extends AbstractCollection<E> implements Queue<E> { public boolean add(E e) { return offer(e); } public E remove() { if (isEmpty()) throw new NoSuchElementException(); return poll(); } public E element() { if (isEmpty()) throw new NoSuchElementException(); return peek(); } }
