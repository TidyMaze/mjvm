package java.security;
public class PrivilegedActionException extends Exception { public PrivilegedActionException(Exception e) { super(null, e); } public Exception getException() { return (Exception) getCause(); } }
