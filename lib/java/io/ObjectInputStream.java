package java.io;
/** Serialization is not supported. */
public class ObjectInputStream extends DataInputStream implements ObjectInput { public ObjectInputStream(InputStream i) throws IOException { super(i); throw new NotSerializableException("mjvm has no serialization"); } public final Object readObject() throws IOException, ClassNotFoundException { return null; } public void defaultReadObject() throws IOException, ClassNotFoundException {} protected Class<?> resolveClass(ObjectStreamClass c) throws IOException, ClassNotFoundException { return null; } }
