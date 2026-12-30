package java.util.function;
@FunctionalInterface public interface LongConsumer { void accept(long v);
default LongConsumer andThen(LongConsumer g) { return x -> { accept(x); g.accept(x); }; }
}
