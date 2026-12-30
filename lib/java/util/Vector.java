package java.util;
public class Vector<E> extends ArrayList<E> { public E elementAt(int i) { return get(i); } public void addElement(E e) { add(e); } public E lastElement() { return getLast(); }
  public Vector() {} public Vector(int n) {} public Vector(int n, int i) {} public Vector(Collection<? extends E> c) { super(c); } public void copyInto(Object[] a) { System.arraycopy(toArray(), 0, a, 0, size()); } public void removeElementAt(int i) { remove(i); } public void insertElementAt(E e, int i) { add(i, e); } public void setElementAt(E e, int i) { set(i, e); } public boolean removeElement(Object o) { return remove(o); } public void removeAllElements() { clear(); } public E firstElement() { return getFirst(); } public Enumeration<E> elements() { return Collections.enumeration(this); }
public int capacity() { return size(); } public void setSize(int n) { while (size() > n) remove(size() - 1); while (size() < n) add(null); }
}
