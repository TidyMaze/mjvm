package java.net;
public class Proxy { public enum Type { DIRECT, HTTP, SOCKS } public static final Proxy NO_PROXY = new Proxy(Type.DIRECT, null); private final Type t; private final SocketAddress a; public Proxy(Type t, SocketAddress a) { this.t = t; this.a = a; } public Type type() { return t; } public SocketAddress address() { return a; } }
