package java.util.function;
@FunctionalInterface public interface Consumer<T> { void accept(T t); default Consumer<T> andThen(Consumer<? super T> g){return t->{accept(t);g.accept(t);};} }
