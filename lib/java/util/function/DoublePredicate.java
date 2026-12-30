package java.util.function;
@FunctionalInterface public interface DoublePredicate { boolean test(double v);
default DoublePredicate and(DoublePredicate p) { return x -> test(x) && p.test(x); } default DoublePredicate or(DoublePredicate p) { return x -> test(x) || p.test(x); } default DoublePredicate negate() { return x -> !test(x); }
}
