package java.util;
public class EventObject implements java.io.Serializable { protected transient Object source; public EventObject(Object s) { source = s; } public Object getSource() { return source; } public String toString() { return getClass().getName() + "[source=" + source + "]"; } }
