import org.mozilla.javascript.*;
public class TRhino { public static void main(String[] a){ Context c=Context.enter(); c.setOptimizationLevel(-1); Scriptable s=c.initStandardObjects(); System.out.println(Context.toString(c.evaluateString(s,"function f(n){return n<2?n:f(n-1)+f(n-2)} [1,2,3].map(function(x){return x*x}).join('-')+' '+f(20)+' '+JSON.stringify({a:[1,'b']})","t",1,null))); } }
