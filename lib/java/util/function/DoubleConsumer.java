package java.util.function;
@FunctionalInterface public interface DoubleConsumer { void accept(double v);
default DoubleConsumer andThen(DoubleConsumer g) { return x -> { accept(x); g.accept(x); }; }
}
