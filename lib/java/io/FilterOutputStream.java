package java.io;
public class FilterOutputStream extends OutputStream { protected OutputStream out; public FilterOutputStream(OutputStream o) { out = o; } public void write(int b) throws IOException { out.write(b); } public void flush() throws IOException { out.flush(); } public void close() throws IOException { flush(); out.close(); } }
