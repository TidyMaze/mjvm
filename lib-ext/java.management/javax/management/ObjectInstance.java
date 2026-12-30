package javax.management;
public class ObjectInstance implements java.io.Serializable { private final ObjectName n; private final String c; public ObjectInstance(ObjectName n, String c) { this.n = n; this.c = c; } public ObjectName getObjectName() { return n; } public String getClassName() { return c; } }
