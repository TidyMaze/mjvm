package java.io;
/** Serialization is not supported. */
public class ObjectOutputStream extends DataOutputStream implements ObjectOutput { public ObjectOutputStream(OutputStream o) throws IOException { super(o); throw new NotSerializableException("mjvm has no serialization"); } public final void writeObject(Object o) throws IOException {} public void defaultWriteObject() throws IOException {} }
