package java.io;
public class FileWriter extends OutputStreamWriter { public FileWriter(String p) throws IOException { this(p, false); } public FileWriter(String p, boolean a) throws IOException { super(new FileOutputStream(p, a)); } public FileWriter(File f) throws IOException { this(f.getPath(), false); } public FileWriter(File f, boolean a) throws IOException { this(f.getPath(), a); } }
