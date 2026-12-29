package java.io;
public class FileReader extends InputStreamReader { public FileReader(String p) throws FileNotFoundException { super(new FileInputStream(p)); } public FileReader(File f) throws FileNotFoundException { this(f.getPath()); } public FileReader(File f, java.nio.charset.Charset c) throws IOException { this(f.getPath()); } }
