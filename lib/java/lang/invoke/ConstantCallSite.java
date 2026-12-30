package java.lang.invoke;
public class ConstantCallSite extends CallSite { public ConstantCallSite(MethodHandle h) { super(h); } public final MethodHandle getTarget() { return h; } public final void setTarget(MethodHandle x) { throw new UnsupportedOperationException(); } public final MethodHandle dynamicInvoker() { return h; } }
