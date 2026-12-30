import org.antlr.v4.runtime.*; import org.antlr.v4.runtime.misc.*;
public class TAntlr { public static void main(String[] a){ IntervalSet s=IntervalSet.of(1,5); s.add(8); System.out.println(s+" "+s.contains(8)+" "+s.complement(0,10)); System.out.println(CharStreams.fromString("héé").getText(Interval.of(0,1))); } }
