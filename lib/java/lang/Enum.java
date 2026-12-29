package java.lang;
public abstract class Enum<E extends Enum<E>> implements Comparable<E>, java.io.Serializable {
  private final String name; private final int ordinal;
  protected Enum(String n, int o) { name = n; ordinal = o; }
  public final String name() { return name; } public final int ordinal() { return ordinal; } public String toString() { return name; }
  public final int compareTo(E o) { return ordinal - ((Enum<?>) o).ordinal; }
  public final boolean equals(Object o) { return this == o; } public final int hashCode() { return super.hashCode(); }
  public final Class<E> getDeclaringClass() { Class<?> c = getClass(), s = c.getSuperclass(); return (Class<E>) (s == Enum.class ? c : s); }
  public static <T extends Enum<T>> T valueOf(Class<T> c, String n) { for (T t : c.getEnumConstants()) if (((Enum<?>) t).name.equals(n)) return t; throw new IllegalArgumentException("No enum constant " + c.getName().replace('$', '.') + "." + n); }
}
