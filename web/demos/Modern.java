import java.util.*;
import java.util.stream.*;

/** Java 21: records, sealed types, pattern matching, streams. */
public class Modern {
    sealed interface Shape permits Circle, Rect { }
    record Circle(double r) implements Shape { }
    record Rect(double w, double h) implements Shape { }

    static double area(Shape s) {
        return switch (s) {
            case Circle c -> Math.PI * c.r() * c.r();
            case Rect(double w, double h) when w == h -> w * w;
            case Rect(var w, var h) -> w * h;
        };
    }

    public static void main(String[] args) {
        List<Shape> shapes = List.of(new Circle(2), new Rect(3, 3), new Rect(2, 5));
        for (Shape s : shapes) System.out.printf("%-20s area %6.2f%n", s, area(s));

        Map<Integer, List<String>> byLength = Stream
            .of("cat", "bear", "wolf", "tiger", "zebra", "owl")
            .sorted()
            .collect(Collectors.groupingBy(String::length));
        System.out.println(byLength);

        try {
            Object o = "not a number";
            System.out.println((Integer) o);
        } catch (ClassCastException e) {
            System.out.println("Caught: " + e.getMessage());
        }
        throw new IllegalStateException("thrown on purpose, to show the stack trace");
    }
}
