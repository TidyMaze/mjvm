package java.util;
import java.util.function.*;
@FunctionalInterface public interface Comparator<T> { int compare(T a, T b); boolean equals(Object o);
  default Comparator<T> reversed() { return (a, b) -> compare(b, a); }
  default Comparator<T> thenComparing(Comparator<? super T> c) { return (a, b) -> { int r = compare(a, b); return r != 0 ? r : c.compare(a, b); }; }
  default <U extends Comparable<? super U>> Comparator<T> thenComparing(Function<? super T, ? extends U> f) { return thenComparing(comparing(f)); }
  default <U> Comparator<T> thenComparing(Function<? super T, ? extends U> f, Comparator<? super U> c) { return thenComparing(comparing(f, c)); }
  default Comparator<T> thenComparingInt(ToIntFunction<? super T> f) { return thenComparing(comparingInt(f)); } default Comparator<T> thenComparingLong(ToLongFunction<? super T> f) { return thenComparing(comparingLong(f)); } default Comparator<T> thenComparingDouble(ToDoubleFunction<? super T> f) { return thenComparing(comparingDouble(f)); }
  static <T extends Comparable<? super T>> Comparator<T> naturalOrder() { return (a, b) -> a.compareTo(b); } static <T extends Comparable<? super T>> Comparator<T> reverseOrder() { return (a, b) -> b.compareTo(a); }
  static <T, U extends Comparable<? super U>> Comparator<T> comparing(Function<? super T, ? extends U> f) { return (a, b) -> f.apply(a).compareTo(f.apply(b)); } static <T, U> Comparator<T> comparing(Function<? super T, ? extends U> f, Comparator<? super U> c) { return (a, b) -> c.compare(f.apply(a), f.apply(b)); }
  static <T> Comparator<T> comparingInt(ToIntFunction<? super T> f) { return (a, b) -> Integer.compare(f.applyAsInt(a), f.applyAsInt(b)); } static <T> Comparator<T> comparingLong(ToLongFunction<? super T> f) { return (a, b) -> Long.compare(f.applyAsLong(a), f.applyAsLong(b)); } static <T> Comparator<T> comparingDouble(ToDoubleFunction<? super T> f) { return (a, b) -> Double.compare(f.applyAsDouble(a), f.applyAsDouble(b)); }
  static <T> Comparator<T> nullsFirst(Comparator<? super T> c) { return (a, b) -> a == null ? b == null ? 0 : -1 : b == null ? 1 : c.compare(a, b); } static <T> Comparator<T> nullsLast(Comparator<? super T> c) { return (a, b) -> a == null ? b == null ? 0 : 1 : b == null ? -1 : c.compare(a, b); } }
