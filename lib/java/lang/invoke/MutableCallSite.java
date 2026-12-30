package java.lang.invoke;
public class MutableCallSite extends CallSite { public MutableCallSite(MethodHandle h) { super(h); } public MutableCallSite(MethodType t) { super(null); } public final MethodHandle getTarget() { return h; } public void setTarget(MethodHandle x) { h = x; } public final MethodHandle dynamicInvoker() { return new MethodHandle(h.type(), a -> h.invokeWithArguments(a)); } }
