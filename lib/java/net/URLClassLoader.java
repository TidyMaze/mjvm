package java.net;
import java.io.*;
/** Adds its jars and directories to the class path of the VM: class loaders share one namespace. */
public class URLClassLoader extends java.security.SecureClassLoader implements Closeable { private final java.util.List<URL> l = new java.util.ArrayList<>(); public URLClassLoader(URL[] u) { for (URL x : u) addURL(x); } public URLClassLoader(URL[] u, ClassLoader p) { super(p); for (URL x : u) addURL(x); } protected void addURL(URL u) { l.add(u); if ("file".equals(u.getProtocol())) addPath0(u.getPath()); } public URL[] getURLs() { return l.toArray(new URL[0]); } public void close() throws IOException {} }
