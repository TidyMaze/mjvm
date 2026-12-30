package java.time.chrono;
import java.time.*; import java.time.temporal.*;
/** Only the ISO calendar implements these. */
public interface ChronoLocalDate extends Temporal, TemporalAdjuster, Comparable<ChronoLocalDate> { long toEpochDay(); default boolean isBefore(ChronoLocalDate o) { return toEpochDay() < o.toEpochDay(); } default boolean isAfter(ChronoLocalDate o) { return toEpochDay() > o.toEpochDay(); } default boolean isEqual(ChronoLocalDate o) { return toEpochDay() == o.toEpochDay(); } }
