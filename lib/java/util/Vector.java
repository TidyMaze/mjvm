package java.util;
public class Vector<E> extends ArrayList<E> { public E elementAt(int i) { return get(i); } public void addElement(E e) { add(e); } public E lastElement() { return getLast(); } }
