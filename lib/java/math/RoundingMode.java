package java.math;
public enum RoundingMode { UP, DOWN, CEILING, FLOOR, HALF_UP, HALF_DOWN, HALF_EVEN, UNNECESSARY;
public static RoundingMode valueOf(int r) { return values()[r]; }
}
