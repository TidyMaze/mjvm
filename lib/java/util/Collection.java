package java.util;
import java.util.function.*;
public interface Collection<E> extends Iterable<E> { int size(); boolean isEmpty(); boolean contains(Object o); boolean add(E e); boolean remove(Object o); boolean addAll(Collection<? extends E> c); boolean removeAll(Collection<?> c); boolean retainAll(Collection<?> c); boolean containsAll(Collection<?> c); void clear(); Object[] toArray(); <T> T[] toArray(T[] a); default <T> T[] toArray(IntFunction<T[]> f) { return toArray(f.apply(0)); } boolean equals(Object o); int hashCode();
  default boolean removeIf(Predicate<? super E> p) { boolean r = false; for (Iterator<E> i = iterator(); i.hasNext(); ) if (p.test(i.next())) { i.remove(); r = true; } return r; }
  default java.util.stream.Stream<E> stream() { return java.util.stream.Stream.of(iterator()); } default java.util.stream.Stream<E> parallelStream() { return stream(); } }
