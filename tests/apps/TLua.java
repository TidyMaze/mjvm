import org.luaj.vm2.*; import org.luaj.vm2.lib.jse.*;
public class TLua { public static void main(String[] a){ Globals g=JsePlatform.standardGlobals(); System.out.println(g.load("local t={} for i=1,5 do t[#t+1]=i*i end return table.concat(t,',')..string.format('%05.2f',math.pi)").call()); } }
