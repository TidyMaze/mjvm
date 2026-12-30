package java.time.chrono;
import java.time.*; import java.time.temporal.*;
public interface ChronoZonedDateTime<D extends ChronoLocalDate> extends Temporal, Comparable<ChronoZonedDateTime<?>> { Instant toInstant(); default boolean isBefore(ChronoZonedDateTime<?> o) { return toInstant().isBefore(o.toInstant()); } default boolean isAfter(ChronoZonedDateTime<?> o) { return toInstant().isAfter(o.toInstant()); } default boolean isEqual(ChronoZonedDateTime<?> o) { return toInstant().equals(o.toInstant()); } }
