package java.util.stream;
import java.util.*; import java.util.function.*;
/**
 * How streams run. A stage turns the sink of the next stage into its own: a predicate that takes an element,
 * and says whether it wants more. Terminal operations push the whole source through, so numbers are never boxed.
 * `iterator()` feeds the same sinks one element at a time, and keeps what comes out in a queue.
 */
public final class Pipe {
  private Pipe() {}
  private static final Object NULL = new Object();
  /** Elements that come out of a sink fed on demand. */
  static final class Pull<A, B> implements Iterator<B> {
    private final Iterator<? extends A> up; private final Predicate<A> feed; private final ArrayDeque<Object> out; private boolean stopped;
    Pull(Iterator<? extends A> up, Predicate<A> feed, ArrayDeque<Object> out) { this.up = up; this.feed = feed; this.out = out; }
    public boolean hasNext() { while (out.isEmpty()) { if (stopped || !up.hasNext()) return false; stopped = !feed.test(up.next()); } return true; }
    public B next() { if (!hasNext()) throw new NoSuchElementException(); Object x = out.poll(); return x == NULL ? null : (B) x; }
  }
  private static boolean keep(ArrayDeque<Object> q, Object x) { q.add(x == null ? NULL : x); return true; }
  /** Makes an iterator the first time it is needed. */
  private static final class Late<T> implements Iterator<T> { private Supplier<Iterator<T>> s; private Iterator<T> i; Late(Supplier<Iterator<T>> s) { this.s = s; } private Iterator<T> get() { if (i == null) i = s.get(); return i; } public boolean hasNext() { return get().hasNext(); } public T next() { return get().next(); } }

  static <S, R> Stream<R> refs(Function<Predicate<? super R>, S> stage, Consumer<S> push, BiFunction<S, ArrayDeque<Object>, Iterator<?>> pull) { return new Stream<R>() { public void pushTo(Predicate<? super R> s) { push.accept(stage.apply(s)); } public Iterator<R> iterator() { ArrayDeque<Object> q = new ArrayDeque<>(); return (Iterator<R>) pull.apply(stage.apply(x -> keep(q, x)), q); } }; }
  public static <T> Stream<T> of(Iterator<T> i) { return () -> i; }
  /** Asks the collection for its elements when the stream runs, not before. */
  public static <T> Stream<T> of(Iterable<T> c) { return new Stream<T>() { public Iterator<T> iterator() { return new Late<>(c::iterator); } public void pushTo(Predicate<? super T> s) { for (T x : c) if (!s.test(x)) return; } }; }
  public static <T> Stream<T> of(T[] a, int from, int to) { return new Stream<T>() { public Iterator<T> iterator() { return new Iterator<T>() { int i = from; public boolean hasNext() { return i < to; } public T next() { if (i >= to) throw new NoSuchElementException(); return a[i++]; } }; } public void pushTo(Predicate<? super T> s) { for (int i = from; i < to; i++) if (!s.test(a[i])) return; } }; }
  static <T> Stream<T> late(Supplier<List<T>> l) { return of((Iterable<T>) () -> l.get().iterator()); }

  static <S> IntStream ints(Function<IntPredicate, S> stage, Consumer<S> push, BiFunction<S, ArrayDeque<Object>, Iterator<?>> pull) { return new IntStream() { public void pushTo(IntPredicate s) { push.accept(stage.apply(s)); } public PrimitiveIterator.OfInt iterator() { ArrayDeque<Object> q = new ArrayDeque<>(); return ints((Iterator<Integer>) pull.apply(stage.apply(x -> keep(q, x)), q)); } }; }
  static PrimitiveIterator.OfInt ints(Iterator<Integer> i) { return new PrimitiveIterator.OfInt() { public boolean hasNext() { return i.hasNext(); } public int nextInt() { return i.next(); } public Integer next() { return i.next(); } }; }
  public static IntStream of(int[] a, int from, int to) { return new IntStream() { public PrimitiveIterator.OfInt iterator() { return new PrimitiveIterator.OfInt() { int i = from; public boolean hasNext() { return i < to; } public int nextInt() { if (i >= to) throw new NoSuchElementException(); return a[i++]; } }; } public void pushTo(IntPredicate s) { for (int i = from; i < to; i++) if (!s.test(a[i])) return; } }; }
  static IntStream lateInts(Supplier<int[]> a) { return new IntStream() { public PrimitiveIterator.OfInt iterator() { return ints(new Late<Integer>(() -> IntStream.of(a.get()).iterator())); } public void pushTo(IntPredicate s) { IntStream.of(a.get()).pushTo(s); } }; }

  static <S> LongStream longs(Function<LongPredicate, S> stage, Consumer<S> push, BiFunction<S, ArrayDeque<Object>, Iterator<?>> pull) { return new LongStream() { public void pushTo(LongPredicate s) { push.accept(stage.apply(s)); } public PrimitiveIterator.OfLong iterator() { ArrayDeque<Object> q = new ArrayDeque<>(); return longs((Iterator<Long>) pull.apply(stage.apply(x -> keep(q, x)), q)); } }; }
  static PrimitiveIterator.OfLong longs(Iterator<Long> i) { return new PrimitiveIterator.OfLong() { public boolean hasNext() { return i.hasNext(); } public long nextLong() { return i.next(); } public Long next() { return i.next(); } }; }
  public static LongStream of(long[] a, int from, int to) { return new LongStream() { public PrimitiveIterator.OfLong iterator() { return new PrimitiveIterator.OfLong() { int i = from; public boolean hasNext() { return i < to; } public long nextLong() { if (i >= to) throw new NoSuchElementException(); return a[i++]; } }; } public void pushTo(LongPredicate s) { for (int i = from; i < to; i++) if (!s.test(a[i])) return; } }; }
  static LongStream lateLongs(Supplier<long[]> a) { return new LongStream() { public PrimitiveIterator.OfLong iterator() { return longs(new Late<Long>(() -> LongStream.of(a.get()).iterator())); } public void pushTo(LongPredicate s) { LongStream.of(a.get()).pushTo(s); } }; }

  static <S> DoubleStream doubles(Function<DoublePredicate, S> stage, Consumer<S> push, BiFunction<S, ArrayDeque<Object>, Iterator<?>> pull) { return new DoubleStream() { public void pushTo(DoublePredicate s) { push.accept(stage.apply(s)); } public PrimitiveIterator.OfDouble iterator() { ArrayDeque<Object> q = new ArrayDeque<>(); return doubles((Iterator<Double>) pull.apply(stage.apply(x -> keep(q, x)), q)); } }; }
  static PrimitiveIterator.OfDouble doubles(Iterator<Double> i) { return new PrimitiveIterator.OfDouble() { public boolean hasNext() { return i.hasNext(); } public double nextDouble() { return i.next(); } public Double next() { return i.next(); } }; }
  public static DoubleStream of(double[] a, int from, int to) { return new DoubleStream() { public PrimitiveIterator.OfDouble iterator() { return new PrimitiveIterator.OfDouble() { int i = from; public boolean hasNext() { return i < to; } public double nextDouble() { if (i >= to) throw new NoSuchElementException(); return a[i++]; } }; } public void pushTo(DoublePredicate s) { for (int i = from; i < to; i++) if (!s.test(a[i])) return; } }; }
  static DoubleStream lateDoubles(Supplier<double[]> a) { return new DoubleStream() { public PrimitiveIterator.OfDouble iterator() { return doubles(new Late<Double>(() -> DoubleStream.of(a.get()).iterator())); } public void pushTo(DoublePredicate s) { DoubleStream.of(a.get()).pushTo(s); } }; }

  /** Sum of doubles that keeps track of what rounding lost, like the JDK. */
  public static final class Sum { private double high, lost, simple; public void add(double x) { simple += x; plus(x); } private void plus(double x) { double y = x - lost, sum = high + y; lost = (sum - high) - y; high = sum; } public void add(Sum o) { simple += o.simple; plus(o.high); plus(-o.lost); } public double get() { double r = high - lost; return Double.isNaN(r) && Double.isInfinite(simple) ? simple : r; } }
}
