package java.lang.invoke;
public abstract class CallSite { MethodHandle h; CallSite(MethodHandle h) { this.h = h; } public MethodType type() { return h.type(); } public abstract MethodHandle getTarget(); public abstract void setTarget(MethodHandle h); public abstract MethodHandle dynamicInvoker(); }
