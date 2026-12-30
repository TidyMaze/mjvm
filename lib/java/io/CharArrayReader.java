package java.io;
public class CharArrayReader extends StringReader { public CharArrayReader(char[] c) { super(new String(c)); } public CharArrayReader(char[] c, int o, int n) { super(new String(c, o, n)); } }
