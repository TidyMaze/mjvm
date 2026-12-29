package java.util;
public class IllegalFormatConversionException extends IllegalFormatException { public IllegalFormatConversionException(char c, Class<?> k) { super(c + " != " + k.getName()); } }
