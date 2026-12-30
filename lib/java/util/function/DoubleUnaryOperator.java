package java.util.function;
@FunctionalInterface public interface DoubleUnaryOperator { double applyAsDouble(double v); default DoubleUnaryOperator andThen(DoubleUnaryOperator g){return t->g.applyAsDouble(applyAsDouble(t));} default DoubleUnaryOperator compose(DoubleUnaryOperator g){return t->applyAsDouble(g.applyAsDouble(t));}
static DoubleUnaryOperator identity() { return x -> x; }
}
