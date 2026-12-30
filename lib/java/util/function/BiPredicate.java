package java.util.function;
@FunctionalInterface public interface BiPredicate<T,U> { boolean test(T t,U u);
default BiPredicate<T, U> and(BiPredicate<? super T, ? super U> p) { return (a, b) -> test(a, b) && p.test(a, b); } default BiPredicate<T, U> or(BiPredicate<? super T, ? super U> p) { return (a, b) -> test(a, b) || p.test(a, b); } default BiPredicate<T, U> negate() { return (a, b) -> !test(a, b); }
}
