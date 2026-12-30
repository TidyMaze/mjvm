package javax.management;
public class MBeanException extends JMException { public MBeanException(Exception e, String m) { super(m); initCause(e); } }
