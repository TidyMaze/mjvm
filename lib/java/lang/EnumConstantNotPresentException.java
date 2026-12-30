package java.lang;
public class EnumConstantNotPresentException extends RuntimeException { public EnumConstantNotPresentException(Class<? extends Enum> c, String n) { super(c.getName() + "." + n); } }
