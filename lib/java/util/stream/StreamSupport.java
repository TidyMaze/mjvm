package java.util.stream;
import java.util.*;
public final class StreamSupport { public static <T> Stream<T> stream(Spliterator<T> s, boolean p) { return Stream.of(Spliterators.iterator(s)); } }
