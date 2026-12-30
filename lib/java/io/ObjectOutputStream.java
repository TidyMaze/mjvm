package java.io;
/** Serialization is not supported. */
public class ObjectOutputStream extends OutputStream implements ObjectOutput { public ObjectOutputStream(OutputStream o) throws IOException { throw new NotSerializableException("mjvm has no serialization"); } public void write(int b) throws IOException {} public final void writeObject(Object o) throws IOException {} public void defaultWriteObject() throws IOException {} public void writeInt(int i) throws IOException {} }
