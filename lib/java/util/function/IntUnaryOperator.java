package java.util.function;
@FunctionalInterface public interface IntUnaryOperator { int applyAsInt(int v); default IntUnaryOperator andThen(IntUnaryOperator g){return t->g.applyAsInt(applyAsInt(t));} default IntUnaryOperator compose(IntUnaryOperator g){return t->applyAsInt(g.applyAsInt(t));}
static IntUnaryOperator identity() { return x -> x; }
}
