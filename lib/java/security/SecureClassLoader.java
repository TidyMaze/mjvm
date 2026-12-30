package java.security;
public class SecureClassLoader extends ClassLoader { protected SecureClassLoader(ClassLoader p) { super(p); } protected SecureClassLoader() {} protected final Class<?> defineClass(String n, byte[] b, int o, int l, CodeSource c) { return defineClass(n, b, o, l); } }
