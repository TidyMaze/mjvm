import java.util.*;
import java.util.stream.*;

/** Java 21 : records, sealed, switch à motifs, streams. */
public class Moderne {
    sealed interface Forme permits Cercle, Rect { }
    record Cercle(double r) implements Forme { }
    record Rect(double l, double h) implements Forme { }

    static double aire(Forme f) {
        return switch (f) {
            case Cercle c -> Math.PI * c.r() * c.r();
            case Rect(double l, double h) when l == h -> l * l;
            case Rect(var l, var h) -> l * h;
        };
    }

    public static void main(String[] args) {
        List<Forme> formes = List.of(new Cercle(2), new Rect(3, 3), new Rect(2, 5));
        for (Forme f : formes) System.out.printf("%-20s aire %6.2f%n", f, aire(f));

        Map<Integer, List<String>> parTaille = Stream
            .of("chat", "ours", "loup", "tigre", "zèbre", "ara")
            .sorted()
            .collect(Collectors.groupingBy(String::length));
        System.out.println(parTaille);

        try {
            Object o = "pas un nombre";
            System.out.println((Integer) o);
        } catch (ClassCastException e) {
            System.out.println("Attrapé : " + e.getMessage());
        }
        throw new IllegalStateException("exception volontaire, voici la trace");
    }
}
