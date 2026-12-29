package java.util.function;
@FunctionalInterface public interface IntPredicate { boolean test(int v); default IntPredicate and(IntPredicate g){return t->test(t)&&g.test(t);} default IntPredicate or(IntPredicate g){return t->test(t)||g.test(t);} default IntPredicate negate(){return t->!test(t);} }
