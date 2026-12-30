package java.lang;
import java.util.*; import java.util.function.*;
public interface Iterable<T> { Iterator<T> iterator(); default void forEach(Consumer<? super T> c) { for (T t : this) c.accept(t); }
  default Spliterator<T> spliterator() { return java.util.Spliterators.spliteratorUnknownSize(iterator(), 0); }
}
