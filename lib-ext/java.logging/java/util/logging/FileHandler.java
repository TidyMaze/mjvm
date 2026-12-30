package java.util.logging;
public class FileHandler extends StreamHandler { public FileHandler(String f) throws java.io.IOException { this(f, false); } public FileHandler(String f, boolean append) throws java.io.IOException { setLevel(Level.ALL); setOutputStream(new java.io.FileOutputStream(f, append)); } }
