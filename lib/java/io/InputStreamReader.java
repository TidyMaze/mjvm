package java.io;
public class InputStreamReader extends Reader { private final InputStream i; public InputStreamReader(InputStream i) { this.i = i; } public int read() throws IOException { return i.read(); } }
