package java.lang;
public class AssertionError extends Error { public AssertionError() {} public AssertionError(Object o) { super(String.valueOf(o)); } public AssertionError(String m, Throwable c) { super(m, c); } }
