package java.beans;
public class PropertyChangeEvent extends java.util.EventObject { private final String n; private final Object a, b; public PropertyChangeEvent(Object s, String n, Object a, Object b) { super(s); this.n = n; this.a = a; this.b = b; } public String getPropertyName() { return n; } public Object getOldValue() { return a; } public Object getNewValue() { return b; } }
