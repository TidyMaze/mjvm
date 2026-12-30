package java.time.chrono;
import java.time.*; import java.time.temporal.*;
public interface ChronoLocalDateTime<D extends ChronoLocalDate> extends Temporal, TemporalAdjuster, Comparable<ChronoLocalDateTime<?>> { D toLocalDate(); LocalTime toLocalTime(); default boolean isBefore(ChronoLocalDateTime<?> o) { return compareTo(o) < 0; } default boolean isAfter(ChronoLocalDateTime<?> o) { return compareTo(o) > 0; } default boolean isEqual(ChronoLocalDateTime<?> o) { return compareTo(o) == 0; } }
