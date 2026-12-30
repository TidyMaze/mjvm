package java.util.concurrent.locks;
public abstract class AbstractOwnableSynchronizer implements java.io.Serializable { private Thread o; protected final void setExclusiveOwnerThread(Thread t) { o = t; } protected final Thread getExclusiveOwnerThread() { return o; } }
