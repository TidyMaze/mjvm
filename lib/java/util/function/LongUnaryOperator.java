package java.util.function;
@FunctionalInterface public interface LongUnaryOperator { long applyAsLong(long v);
static LongUnaryOperator identity() { return x -> x; } default LongUnaryOperator andThen(LongUnaryOperator g) { return x -> g.applyAsLong(applyAsLong(x)); } default LongUnaryOperator compose(LongUnaryOperator g) { return x -> applyAsLong(g.applyAsLong(x)); }
}
