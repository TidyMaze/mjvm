import java.util.*;
import java.util.function.*;
import java.util.stream.*;

/** Streams: every operation, what it calls and in which order, stopping early, iterators, infinite sources. */
public class Streams {
  static StringBuilder log = new StringBuilder();
  static <T> T seen(String s, T x) { log.append(s).append(x).append(' '); return x; }
  static void out(Object o) { System.out.println(o + (log.length() > 0 ? "   | " + log : "")); log.setLength(0); }
  static Stream<Integer> nums(int n) { return Stream.iterate(1, x -> x + 1).peek(x -> seen("s", x)).limit(n); }
  public static void main(String[] args) {
    // Laziness and order of calls
    out(nums(5).map(x -> seen("m", x * 2)).filter(x -> seen("f", x) > 4).findFirst());
    out(nums(6).sorted(Comparator.reverseOrder()).peek(x -> seen("p", x)).limit(2).toList());
    out(nums(9).skip(2).takeWhile(x -> x < 6).toList()); out(nums(5).dropWhile(x -> x < 3).anyMatch(x -> x == 4)); out(nums(4).allMatch(x -> x < 3)); out(nums(3).noneMatch(x -> x > 5));
    out(nums(3).flatMap(x -> nums(x).map(y -> x * 10 + y)).toList()); out(nums(3).flatMap(x -> x == 2 ? null : Stream.of(x, -x)).limit(3).toList()); out(Stream.of(1, 2, 3).flatMap(x -> nums(9).limit(2)).limit(3).toList());
    out(Stream.concat(nums(2), Stream.of(7, 8)).toList()); out(Stream.of(3, 1, 3, 2, 1).distinct().sorted().toList()); out(nums(0).toList()); out(nums(4).limit(0).count()); out(nums(5).skip(9).findAny());
    out(Stream.<Object>of(1, "a", 2.5).<String>mapMulti((x, c) -> { if (!(x instanceof String)) { c.accept(x + "!"); c.accept(x + "?"); } }).limit(3).toList());
    // Infinite sources
    out(Stream.generate(() -> "z").limit(3).collect(Collectors.joining(","))); out(IntStream.iterate(1, x -> x * 3).filter(x -> x % 2 == 1).limit(5).sum()); out(LongStream.iterate(1, x -> x < 1000, x -> x * 2).boxed().toList()); out(IntStream.iterate(5, x -> x - 1).takeWhile(x -> x > 0).mapToObj(Integer::toString).collect(Collectors.joining("-")));
    out(Stream.of(1, 2).flatMap(x -> Stream.iterate(x, y -> y + 2)).limit(4).toList()); out(IntStream.range(0, 1_000_000_000).filter(x -> x % 7 == 6).findFirst()); out(IntStream.of(4, 5).flatMap(x -> IntStream.iterate(x, y -> y + 1)).anyMatch(x -> x == 40));
    // Iterators pull one element at a time
    Iterator<Integer> it = nums(5).map(x -> seen("m", x)).filter(x -> x % 2 == 1).iterator(); out(it.next()); out(it.hasNext()); out(it.next() + " " + it.next() + " " + it.hasNext()); try { it.next(); } catch (NoSuchElementException e) { out("none"); }
    PrimitiveIterator.OfInt pi = IntStream.rangeClosed(1, 6).map(x -> (int) seen("i", x)).skip(1).limit(3).iterator(); int t = 0; while (pi.hasNext()) t += pi.nextInt(); out(t); Iterator<String> ni = Stream.of("a", null, "b").map(x -> x).iterator(); out(ni.next() + ni.next() + ni.next()); out(nums(4).sorted().iterator().next());
    int k = 0; for (Iterator<Integer> i = Stream.of(1, 2, 3).flatMap(x -> Stream.of(x, x)).iterator(); i.hasNext(); ) k = k * 10 + i.next(); out(k); Spliterator<Integer> sp = nums(3).spliterator(); sp.tryAdvance(x -> seen("a", x)); sp.forEachRemaining(x -> seen("r", x)); out("split"); out(StreamSupport.stream(List.of(4, 5, 6).spliterator(), false).map(x -> x + 1).limit(2).toList());
    // Late binding: the source is read when the stream runs
    List<String> late = new ArrayList<>(List.of("x")); Stream<String> ls = late.stream(); late.add("y"); out(ls.collect(Collectors.toList()));
    // Numbers
    int[] a = { 5, -3, 9, 9, 0, 2 }; out(Arrays.toString(Arrays.stream(a).sorted().distinct().toArray()) + Arrays.stream(a, 1, 4).sum() + IntStream.of(a).max() + IntStream.of(a).min() + IntStream.of(a).average() + IntStream.of(a).summaryStatistics()); out(IntStream.empty().max() + " " + IntStream.empty().average() + " " + IntStream.empty().sum() + " " + DoubleStream.empty().min());
    out(DoubleStream.of(0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1).sum() + " " + DoubleStream.of(1e100, 1, -1e100).sum() + " " + DoubleStream.of(0.3, 0.1, 0.2).average() + " " + DoubleStream.of(Double.POSITIVE_INFINITY, 1).sum() + " " + DoubleStream.of(1, Double.NaN).max() + " " + Stream.of(0.1, 0.2, 0.3).collect(Collectors.summingDouble(x -> x)) + " " + Stream.of(0.1, 0.2, 0.3).collect(Collectors.averagingDouble(x -> x)) + " " + DoubleStream.of(0.1, 0.2, 0.3).summaryStatistics().getSum());
    out(IntStream.range(0, 5).mapToLong(x -> x * 3_000_000_000L).sum() + " " + IntStream.range(0, 5).asDoubleStream().map(Math::sqrt).sum() + " " + LongStream.rangeClosed(1, 20).reduce(1, (x, y) -> x * y) + " " + LongStream.range(3, 1).count() + " " + LongStream.of(3, 4).mapToInt(x -> (int) x).boxed().toList() + " " + DoubleStream.of(1.5, 2.5).mapToLong(Math::round).sum() + " " + IntStream.rangeClosed(Integer.MAX_VALUE - 2, Integer.MAX_VALUE).count());
    out(IntStream.range(0, 20).skip(3).peek(x -> seen("", x)).limit(4).filter(x -> x > 4).boxed().collect(Collectors.toList())); out(IntStream.concat(IntStream.of(1), IntStream.of(2, 3)).mapToObj(x -> "n" + x).toList()); out(IntStream.of(1, 2, 3).collect(ArrayList::new, ArrayList::add, ArrayList::addAll)); out(IntStream.of(3, 4).reduce((x, y) -> x * y) + " " + IntStream.range(0, 9).dropWhile(x -> x < 7).sum() + " " + IntStream.of(1, 1, 2).distinct().count()); out(Stream.of("aa", "b").mapToInt(String::length).sum() + Stream.of("aa", "b").mapToDouble(String::length).sum() + Stream.of(1, 2).flatMapToInt(x -> IntStream.range(0, x)).sum()); out("héllo".chars().filter(Character::isLetter).mapToObj(c -> "" + (char) c).collect(Collectors.joining("|")));
    // Collectors and reductions
    List<String> w = List.of("pear", "fig", "apple", "kiwi", "plum", "date"); out(w.stream().collect(Collectors.groupingBy(String::length, TreeMap::new, Collectors.mapping(s -> s.charAt(0), Collectors.toList())))); out(w.stream().collect(Collectors.partitioningBy(s -> s.contains("i"), Collectors.counting()))); out(w.stream().reduce("", (x, y) -> x + y.charAt(0)) + w.stream().reduce(0, (n, s) -> n + s.length(), Integer::sum) + w.stream().max(Comparator.comparing(String::length)) + w.stream().min(Comparator.naturalOrder())); out(Arrays.toString(w.stream().map(String::length).toArray(Integer[]::new)) + w.stream().toArray().length + w.stream().count()); out(w.stream().sorted(Comparator.comparing(String::length).thenComparing(Comparator.reverseOrder())).toList());
    out(w.stream().collect(Collectors.teeing(Collectors.counting(), Collectors.joining(), (n, s) -> n + s))); out(w.stream().collect(StringBuilder::new, StringBuilder::append, StringBuilder::append)); try { Stream.of(1, null).map(x -> x + 1).toList(); } catch (NullPointerException e) { out("NPE"); } try { nums(3).limit(-1); } catch (IllegalArgumentException e) { out(e.getMessage()); } try { w.stream().map(x -> x).toList().add("no"); } catch (UnsupportedOperationException e) { out("fixed"); }
    // Hot
    long h = 0; for (int r = 0; r < 300; r++) { int q = r; h = h * 31 + IntStream.range(0, 1000).filter(x -> x % 3 == q % 3).mapToLong(x -> x * (long) q).map(x -> x ^ q).sum(); h = h * 31 + w.stream().filter(s -> s.length() > q % 5).mapToInt(String::hashCode).sum(); h = h * 31 + Stream.iterate(q, x -> x + 3).limit(50).map(x -> x * 2).skip(5).reduce(0, Integer::sum); h = h * 31 + IntStream.range(0, 100).boxed().sorted(Comparator.reverseOrder()).limit(q % 10 + 1).mapToInt(x -> x).sum(); } out(h);
  }
}
