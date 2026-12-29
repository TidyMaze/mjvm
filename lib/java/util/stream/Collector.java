package java.util.stream;
import java.util.function.*;
public interface Collector<T, A, R> { Supplier<A> supplier(); BiConsumer<A, T> accumulator(); Function<A, R> finisher(); record Of<T, A, R>(Supplier<A> supplier, BiConsumer<A, T> accumulator, Function<A, R> finisher) implements Collector<T, A, R> {} }
