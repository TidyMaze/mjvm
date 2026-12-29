package java.lang;
public abstract class Record {
  protected Record() {}
  private native Object[] vals(); private native String[] names();
  public boolean equals(Object o) { if (this == o) return true; if (o == null || o.getClass() != getClass()) return false; Object[] a = vals(), b = ((Record) o).vals(); for (int i = 0; i < a.length; i++) if (!java.util.Objects.equals(a[i], b[i])) return false; return true; }
  public int hashCode() { int h = 0; for (Object o : vals()) h = h * 31 + java.util.Objects.hashCode(o); return h; }
  public String toString() { Object[] v = vals(); String[] n = names(); StringBuilder b = new StringBuilder(getClass().getSimpleName()).append('['); for (int i = 0; i < v.length; i++) { if (i > 0) b.append(", "); b.append(n[i]).append('=').append(v[i]); } return b.append(']').toString(); }
}
