package java.io;
/** Never there: input and output are plain streams. */
public class Console implements Flushable { private Console() {} public PrintWriter writer() { return null; } public String readLine() { return null; } public char[] readPassword() { return null; } public void flush() {} }
