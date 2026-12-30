package java.io;
public class ObjectStreamClass implements Serializable { private final Class<?> c; private ObjectStreamClass(Class<?> c) { this.c = c; } public static ObjectStreamClass lookup(Class<?> c) { return new ObjectStreamClass(c); } public String getName() { return c.getName(); } }
