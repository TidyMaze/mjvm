package java.lang;
public final class MatchException extends RuntimeException { public MatchException(String m, Throwable c) { super(m); initCause(c); } }
