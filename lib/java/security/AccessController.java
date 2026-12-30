package java.security;
public final class AccessController { public static <T> T doPrivileged(PrivilegedAction<T> a) { return a.run(); } public static <T> T doPrivileged(PrivilegedExceptionAction<T> a) throws PrivilegedActionException { try { return a.run(); } catch (RuntimeException e) { throw e; } catch (Exception e) { throw new PrivilegedActionException(e); } }
  public static AccessControlContext getContext() { return new AccessControlContext(); } public static <T> T doPrivileged(PrivilegedAction<T> a, AccessControlContext c) { return a.run(); }
}
