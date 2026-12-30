package java.util.function;
@FunctionalInterface public interface LongPredicate { boolean test(long v);
default LongPredicate and(LongPredicate p) { return x -> test(x) && p.test(x); } default LongPredicate or(LongPredicate p) { return x -> test(x) || p.test(x); } default LongPredicate negate() { return x -> !test(x); }
}
