package javax.management;
public interface MBeanServer { ObjectInstance registerMBean(Object o, ObjectName n) throws InstanceAlreadyExistsException, MBeanRegistrationException, NotCompliantMBeanException; void unregisterMBean(ObjectName n) throws InstanceNotFoundException, MBeanRegistrationException; boolean isRegistered(ObjectName n); Integer getMBeanCount(); }
