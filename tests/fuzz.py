# Generates random Java programs, and compares mjvm (JIT and -Xint) with HotSpot. Usage: fuzz.py seed count
import random,sys,subprocess,os
seed,cnt=int(sys.argv[1]),int(sys.argv[2]); random.seed(seed); R=random.random; C=random.choice
T=['int','long','double','float']
def lit(t):
    if t=='int': return C(['0','1','-1','2','7','31','-13','1000','65535','0x7fffffff','0x80000000',str(random.randint(-10**9,10**9))])
    if t=='long': return C(['0L','1L','-1L','3L','1000000007L','Long.MIN_VALUE','Long.MAX_VALUE',str(random.randint(-10**17,10**17))+'L'])
    return C(['0.0','1.5','-2.25','1e10','0.1','-0.0','1e-3','Double.NaN','3e300'])if t=='double' else C(['0f','1.5f','-2.25f','1e10f','0.1f'])
class G:
    def __init__(s): s.v={t:[] for t in T}; s.n=0; s.d=0; s.ro=set()
    def var(s,t): return C(s.v[t]) if s.v[t] and R()<.8 else lit(t)
    def e(s,t,d=0):
        if d>3 or R()<.25: return s.var(t)
        r=R()
        if r<.12: u=C(T); return f'({t})({s.e(u,d+1)})'
        if r<.2: return f'({s.b(d+1)} ? {s.e(t,d+1)} : {s.e(t,d+1)})'
        if r<.24 and t in('int','double'): return C({'int':[f'fs[({s.e("int",d+1)}) & {C([0,1,3,7])}].f({s.e("int",d+1)})',f'o.g({s.e("int",d+1)})',f'oa[({s.e("int",d+1)}) & 3].g({s.e("int",d+1)})',f'h3({s.e("int",d+1)}, {s.e("int",d+1)})',f'h4({s.e("int",d+1)})'],'double':[f'o.k({s.e("double",d+1)}, {s.e("long",d+1)})',f'h5({s.e("double",d+1)}, {s.e("float",d+1)})']}[t])
        if r<.26 and t=='int': return C([f'(byte)({s.e("int",d+1)})',f'(char)({s.e("int",d+1)})',f'(short)({s.e("int",d+1)})',f'ia[({s.e("int",d+1)}) & 15]',f'ia[{s.e("int",d+1)}]',f'ba[({s.e("int",d+1)}) & 7]',f'ca[({s.e("int",d+1)}) & 7]',f'o.i',f'Long.compare({s.e("long",d+1)}, {s.e("long",d+1)})',f'oa[({s.e("int",d+1)}) & 3].i'])
        if r<.3: return {'int':f'h{C([0,1,2])}({s.e("int",d+1)}, {s.e("long",d+1)}, {s.e("double",d+1)})','long':f'la[({s.e("int",d+1)}) & 7]','double':C(['o.d',f'da[({s.e("int",d+1)}) & 7]',f'Math.sqrt({s.e("double",d+1)})']),'float':f'fa[({s.e("int",d+1)}) & 7]'}[t]
        if r<.34 and t!='float': return {'int':'si','long':C(['sl','o.l']),'double':'sd'}[t]
        if r<.4: return f'(-({s.e(t,d+1)}))'
        if t in('int','long') and r<.55: return f'(({s.e(t,d+1)}) {C(["<<",">>",">>>"])} ({s.e(C(["int","long"]),d+1)}))'
        if t in('int','long') and r<.65: k=C(['3','7','10','16','1000','-5','1','-1','641','65536','2147483647','-2147483648']); return f'(({s.e(t,d+1)}) {C("/%")} {k})'
        ops=['+','-','*','/','%']+(['&','|','^','&','^'] if t in('int','long') else []); return f'(({s.e(t,d+1)}) {C(ops)} ({s.e(t,d+1)}))'
    def b(s,d=0):
        r=R(); t=C(T)
        if r<.1: return f'!({s.b(d+1)})'
        if r<.25 and d<4: return f'({s.b(d+1)} {C(["&&","||"])} {s.b(d+1)})'
        if r<.3: return f'on {C(["==","!="])} null'
        return f'({s.e(t,d+1)}) {C(["<","<=",">",">=","==","!="])} ({s.e(t,d+1)})'
    def lv(s,t):
        w=[x for x in s.v[t] if x not in s.ro]; return C(w) if w else None
    def st(s,ind,d):
        p='  '*ind; r=R(); t=C(T)
        if r<.3: s.n+=1; n=f'v{s.n}'; l=f'{p}{t} {n} = {s.e(t)};\n'; s.v[t].append(n); return l
        if r<.55:
            n=s.lv(t); 
            if n: return f'{p}{n} {C(["=","+=","-=","*="]+(["^=","|=","<<=","/="] if t in("int","long") else []))} {s.e(t)};\n'
        if r<.68: return p+C([f'ia[({s.e("int")}) & 15] = {s.e("int")};',f'la[({s.e("int")}) & 7] = {s.e("long")};',f'da[({s.e("int")}) & 7] = {s.e("double")};',f'fa[({s.e("int")}) & 7] = {s.e("float")};',f'ba[({s.e("int")}) & 7] = (byte)({s.e("int")});',f'o.i = {s.e("int")};',f'o.l = {s.e("long")};',f'o.d = {s.e("double")};',f'si += {s.e("int")};',f'sl ^= {s.e("long")};',f'sd = {s.e("double")};',f'o = oa[({s.e("int")}) & 3];',f'oa[({s.e("int")}) & 3] = new O(si++);',f'on = {C(["null","o"])};',
            # objects that may never leave the method: see src/scalar.rs
            f'{{ O t = new O({s.e("int")}); t.i ^= {s.e("int")}; t.d += {s.e("double")}; si += t.g({s.e("int")}); sl ^= t.l; sd = t.k(sd, {s.e("long")}); }}',
            f'{{ O t = new O({s.e("int")}), u = R2.pick(t, {s.b()}); u.i++; si += t.i - u.i; if ({s.b()}) o = u; }}',
            f'{{ Integer z = {s.e("int")}; Long w = {s.e("long")}; Object y = z; si ^= z; sl += w + (y instanceof Integer q ? q : 0); if ({s.b()}) si += y.hashCode(); }}',
            f'{{ int[] w = {{ {s.e("int")}, {s.e("int")}, si }}; w[1] += w[0]; byte[] y = {{ (byte) ({s.e("int")}), 1 }}; y[1] = (byte) w[1]; si = w[2] ^ w[1] ^ y[1] + y[0] + w[({s.e("int")}) & 3]; }}',
            f'{{ R2 t = new R2({s.e("int")}, new R2({s.e("int")}, null)); si += t.n().v() / (t.v() | 1); if (t.v() == si) System.out.println(t); }}',
        ])+'\n'
        if d>3: return ''
        def blk(k=None):
            sv={t:list(x) for t,x in s.v.items()}; b=''.join(s.st(ind+1,d+1) for _ in range(k or random.randint(1,4))); s.v=sv; return b
        if r<.74: return f'{p}if ({s.b()}) {{\n{blk()}{p}}} else {{\n{blk()}{p}}}\n'
        if r<.86:
            s.n+=1; n=f'i{s.n}'; sv={t:list(x) for t,x in s.v.items()}; s.v['int'].append(n); s.ro.add(n); b=blk(); s.v=sv; x=C(['',f'{p}  if ({s.b()}) break;\n',f'{p}  if ({s.b()}) continue;\n']); return f'{p}for (int {n} = 0; {n} < {random.randint(2,9 if d else 40)}; {n}++) {{\n{b}{x}{p}}}\n'
        if r<.94: s.n+=1; ex=f"e{s.n}"; return f'{p}try {{\n{blk()}{p}}} catch ({C(["ArithmeticException","RuntimeException","IndexOutOfBoundsException"])} {ex}) {{\n{blk(1)}{p}  si += {ex}.getMessage() == null ? 1 : {ex}.getMessage().length();\n{p}}}{C([""," finally { si++; }"])}\n'
        return f'{p}switch (({s.e("int")}) & {C([3,7])}) {{\n'+''.join(f'{p}case {k}:\n{blk(1)}{C([p+"  break;"+chr(10),""])}' for k in random.sample(range(8),4))+f'{p}default:\n{blk(1)}{p}}}\n'
def prog(name):
    o=f'''public class {name} {{ static class O {{ int i; long l; double d; O(int x) {{ i = x; l = x * 3L; d = x / 2.0; }} int g(int q) {{ i += q; return i ^ q; }} double k(double a, long b) {{ if (b > 5) l += b; return a * d + b; }} }} static class Q extends O {{ Q(int x) {{ super(x); }} int g(int q) {{ si++; return super.g(q) + ia[q & 15]; }} }}
  record R2(int v, R2 n) {{ static O pick(O a, boolean b) {{ return b ? a : new O(a.i); }} }}
  interface F {{ int f(int x); }} static F[] fs = {{ x -> x + 1, x -> 100 / x, x -> H.at(x & 31), Q1::t, x -> new O(x).g(3), new F() {{ int z; public int f(int x) {{ return z += x; }} }}, x -> (int) h5(x, 2f), x -> x * 31 }}; static class H {{ static int at(int q) {{ return ia[q]; }} }} static class Q1 {{ static int t(int x) {{ return x >>> 3; }} }}
  static int h3(int a, int b) {{ int s = 0; for (int i = 0; i < (a & 7); i++) s += i * b; return s; }} static int h4(int a) {{ return h3(a, a >> 2) % (a & 63) + ia[a & 17]; }} static double h5(double a, float b) {{ return a > b ? a - b : si + h3((int) b, 3); }}
 
  static int si; static long sl; static double sd; static int[] ia; static long[] la; static double[] da; static float[] fa; static byte[] ba; static char[] ca; static O[] oa; static int dep;
  static int h0(int a, long b, double c) {{ return a * 31 + (int) b; }} static int h1(int a, long b, double c) {{ if (dep++ > 200) return 0; return c > a ? (int) (b % 7) : a / (int) (b | 1); }} static int h2(int a, long b, double c) {{ return a <= 0 || dep++ > 200 ? 1 : h2(a >> 3, b + 1, c) + ca[a & 7]; }}
'''
    M=random.randint(2,4)
    for i in range(M):
        g=G(); g.v={'int':['a','x'],'long':['b'],'double':['c'],'float':['f']}; body=''.join(g.st(2,0) for _ in range(random.randint(4,10))); rt=C(T)
        o+=f'  static {rt} m{i}(int a, long b, double c, float f, int x, O o) {{ O on = null; \n{body}    return {g.e(rt)};\n  }}\n'
    o+='''  static void init() { si = 1; sl = 2; sd = 3; ia = new int[16]; la = new long[8]; da = new double[8]; fa = new float[8]; ba = new byte[8]; ca = new char[8]; oa = new O[4]; for (int i = 0; i < 16; i++) { ia[i] = i * 77 - 300; la[i & 7] = i * 1234567891L; da[i & 7] = i * 1.25; fa[i & 7] = i / 3f; ba[i & 7] = (byte) (i * 50); ca[i & 7] = (char) (i * 9999); oa[i & 3] = (i & 2) == 0 ? new O(i) : new Q(i); } }
  public static void main(String[] z) { long h = 0; init(); for (int k = 0; k < 1500; k++) { if (k % 100 == 0) { System.out.println(k + " " + h + " " + si + " " + sl + " " + sd); init(); } dep = 0;
'''
    for i in range(M): o+=f'    try {{ var r = m{i}(k * 7919 - 5000, (k - 700L) * 1000003L * k, k / 7.0 - 50, k * 0.3f, k & 31, oa[k & 3]); h = h * 31 + Double.hashCode(r) + String.valueOf(r).hashCode(); }} catch (RuntimeException e) {{ h = h * 17 + e.toString().hashCode(); }}\n'
    return o+'  } System.out.println(h); int q = 0; for (O x : oa) q = q * 31 + x.i; for (int x : ia) q = q * 31 + x; for (long x : la) q = q * 31 + Long.hashCode(x); for (double x : da) q = q * 31 + Double.hashCode(x); System.out.println(q); } }\n'
os.makedirs('out/f',exist_ok=True); env=dict(os.environ,JAVA_TOOL_OPTIONS='',_JAVA_OPTIONS=''); ns=[]
for i in range(cnt):
    n=f'F{seed}_{i}'; open(f'out/f/{n}.java','w').write(prog(n)); ns.append(n)
BIN=os.environ.get('MJVM','out/mjvm'); good=[]
for i in range(0,cnt,25):
    b=ns[i:i+25]; r=subprocess.run(['javac','-nowarn','-Xmaxerrs','5','-d','out/f']+[f'out/f/{n}.java' for n in b],env=env,capture_output=True,text=True)
    if r.returncode:
        for n in b:
            if not subprocess.run(['javac','-nowarn','-d','out/f',f'out/f/{n}.java'],env=env,capture_output=True).returncode: good.append(n)
    else: good+=b
ko=0; web=os.environ.get('WASM')  # WASM=1: also compares out/mjvm.wasm under Node.js
def archive(n):
    import struct,glob
    with open(f'out/f/{n}.bin','wb') as o:
        for f in glob.glob(f'out/f/{n}.class')+glob.glob(f'out/f/{n}$*.class'):
            c=open(f,'rb').read(); k=os.path.basename(f)[:-6].encode(); o.write(struct.pack('>IIHH',12+len(k),12+len(k),1,len(k))+k+struct.pack('>II',len(c),len(c))+c)
for n in good:
    def run(c):
        try: r=subprocess.run(c+['-cp','out/f',n],env=env,capture_output=True,text=True,timeout=30); return r.stdout+(f'crash {r.returncode} {r.stderr[-300:]}' if r.returncode<0 else '')
        except subprocess.TimeoutExpired: return 'TIMEOUT'
    a,b,c=run(['java','-XX:TieredStopAtLevel=1']),run([BIN]),run([BIN,'-Xint'])
    if web:
        archive(n); r=subprocess.run(['node','web/node.js',f'out/f/{n}.bin',n],env=dict(env,DEBUG='1'),capture_output=True,text=True,timeout=60)
        if r.stdout!=a or '[jit]' in r.stderr: ko+=1; print('WASM',n,r.stderr[-300:])
    if not(a==b==c): ko+=1; print('DIFF',n,'jit' if a==c else 'int+jit' if b==c else 'both', [x[-150:] for x in (a,b,c)] if ko<4 else '')
print(f'{len(good)}/{cnt} programs compiled, {ko} differences')
