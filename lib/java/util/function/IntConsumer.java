package java.util.function;
@FunctionalInterface public interface IntConsumer { void accept(int v);
default IntConsumer andThen(IntConsumer g) { return x -> { accept(x); g.accept(x); }; }
}
