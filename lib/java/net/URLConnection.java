package java.net;
/** There is no client side for URLs: opening one always fails. */
public abstract class URLConnection { protected URL url; protected URLConnection(URL u) { url = u; } public URL getURL() { return url; } public abstract void connect() throws java.io.IOException; public java.io.InputStream getInputStream() throws java.io.IOException { throw new java.io.IOException("mjvm cannot open " + url); } }
