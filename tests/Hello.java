import java.util.*;
public class Hello { public static void main(String[] a) { System.out.println("Bonjour é " + 42 + " " + 1.5 + ' ' + List.of(1, 2, 3)); Map<String,Integer> m = new HashMap<>(); for (String s : "a b c a b a".split(" ")) m.merge(s, 1, Integer::sum); System.out.println(m); } }
