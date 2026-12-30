package java.util.function;
@FunctionalInterface public interface BiConsumer<T,U> { void accept(T t,U u);
default BiConsumer<T, U> andThen(BiConsumer<? super T, ? super U> g) { return (a, b) -> { accept(a, b); g.accept(a, b); }; }
}
