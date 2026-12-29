// Bytecode à pile -> code à registres. La pile virtuelle élimine presque tous les load/store/dup/swap.
#include "jvm.h"
typedef struct { char t; u8 k; u16 r; Val c; } E;     // k : 0 registre, 1 constante
static Method *M; static Ins *out; static u16 *bpc; static int n, cap, sp, Tg, Tf, ML, MS, lastdef, curpc;
static E st[65536 / 16]; static u8 *lty; static u16 *alias;
#define FPT(t) ((t) == 'F' || (t) == 'D')

Ins *emit(int op, int a, int b, int c) {
  if (n == cap) { cap = cap ? cap * 2 : 256; out = realloc(out, cap * sizeof *out); bpc = realloc(bpc, cap * sizeof *bpc); }
  bpc[n] = curpc; Ins *i = &out[n++]; *i = (Ins){ op, a, b, c }; return i; }
static int used(int r, int except) { for (int i = 0; i < sp; i++) if (i != except && !st[i].k && st[i].r == r) return 1; return 0; }
static int tmp(int idx, char t, int except) {         // registre temporaire libre, de préférence canonique
  int b = FPT(t) ? Tf : Tg; if (idx < MS + 2 && !used(b + idx, except)) return b + idx;
  for (int i = MS + 1;; i--) if (!used(b + i, except)) return b + i; }
static void rename_(int r, char t) {                  // libère le registre r encore référencé par la pile
  if (!used(r, -1)) return; int q = tmp(MS + 1, t, -1); emit(MOV, q, r, t); for (int i = 0; i < sp; i++) if (!st[i].k && st[i].r == r) st[i].r = q; }
static void mat(int i) { if (st[i].k) { int r = tmp(i, st[i].t, i); emit(LDC, r, 0, st[i].t)->u = st[i].c.u; st[i].k = 0; st[i].r = r; } }
static void flush(int cnt) {                          // met les cnt premières entrées en place canonique
  for (int i = 0; i < cnt; i++) { int r = (FPT(st[i].t) ? Tf : Tg) + i; if (!st[i].k && st[i].r == r) continue;
    E s = st[i]; rename_(r, s.t);
    if (s.k) emit(LDC, r, 0, s.t)->u = s.c.u; else emit(MOV, r, s.r, s.t); st[i].k = 0; st[i].r = r; } }
static void push(char t, int r) { st[sp++] = (E){ t, 0, r }; }
static void pushc(char t, Val c) { st[sp++] = (E){ t, 1, 0, c }; }
static Ins *def(int op, char t, int b, int c) { int r = tmp(sp, t, -1); lastdef = n; Ins *i = emit(op, r, b, c); push(t, r); return i; }
static int lreg(int l, char t) { return FPT(t) ? (lty[l] & 1 ? alias[l] : l) : (lty[l] & 4 ? alias[l] : l); } // lty : 1 gpr de base, 2 fp vu, 4 fp de base (arg) avec gpr en alias
static void store(int l, char t) {
  int r = lreg(l, t); sp--; E e = st[sp];
  if (used(r, -1)) { sp++; rename_(r, t); sp--; e = st[sp]; }
  else if (!e.k && lastdef >= 0 && lastdef + 1 + (HASARGS(out[lastdef].op) ? out[lastdef].c : 0) == n && out[lastdef].a == e.r && e.r >= (FPT(t) ? Tf : Tg) && !used(e.r, -1)) { out[lastdef].a = r; lastdef = -1; return; }
  if (e.k) emit(LDC, r, 0, t)->u = e.c.u; else if (e.r != r) emit(MOV, r, e.r, t); lastdef = -1; }
static void bin(int op, char t, int immop, int comm) { // op binaire, variante immédiate si constante à droite
  if (comm && st[sp - 2].k && !st[sp - 1].k) { E x = st[sp - 1]; st[sp - 1] = st[sp - 2]; st[sp - 2] = x; }
  if (immop && st[sp - 1].k && !((immop == IDIVI || immop == IREMI || immop == LDIVI || immop == LREMI) && (t == 'J' ? st[sp - 1].c.j == 0 : st[sp - 1].c.i == 0))) {
    i64 c = st[sp - 1].t == 'J' ? st[sp - 1].c.j : st[sp - 1].c.i;
    if (c == (i32)c) { mat(sp - 2); int b = st[sp - 2].r; sp -= 2; def(immop, t, b, 0)->i = c; return; } }
  mat(sp - 1); mat(sp - 2); int b = st[sp - 2].r, c = st[sp - 1].r; sp -= 2; def(op, t, b, c); }
static void un(int op, char t) { mat(sp - 1); int b = st[--sp].r; def(op, t, b, 0); }
static char *types(void) { char *s = xalloc(sp + 2); for (int i = 0; i < sp; i++) s[i] = st[i].t; return s; }
static char **at;                                     // état de pile à chaque cible de saut
static void target(int pc) { if (!at[pc]) at[pc] = types(); }
static void br(int op, int pops, int isimm, int to) { // saut conditionnel : opérandes au sommet
  if (isimm) mat(sp - 2); else for (int i = 1; i <= pops; i++) mat(sp - i);
  flush(sp - pops); i32 im = isimm ? (st[sp - 1].t == 'J' ? (i32)st[sp - 1].c.j : st[sp - 1].c.i) : 0;
  int a = pops ? st[sp - pops].r : 0, b = pops > 1 && !isimm ? st[sp - 1].r : 0; sp -= pops;
  Ins *i = emit(op, a, b, 0); i->i = im; i->t = to; target(to); }
static void args(int cnt) {                           // cnt entrées du sommet -> liste de registres dans les Ins suivantes
  u16 *l = malloc((cnt * 2 + 8) * 2); int k = 0; for (int i = sp - cnt; i < sp; i++) mat(i);
  int at_ = n; for (int i = sp - cnt; i < sp; i++) { l[k++] = st[i].r; if (st[i].t == 'J' || st[i].t == 'D') l[k++] = st[i].r; }
  sp -= cnt; (void)at_; int x = (k + 7) / 8; int h = n; emit(NOP, NOREG, k, x); for (int i = 0; i < x; i++) { u16 q[8] = {0}; for (int j = 0; j < 8 && i * 8 + j < k; j++) q[j] = l[i * 8 + j]; memcpy(emit(0, 0, 0, 0), q, 16); }
  free(l); lastdef = h; }
static void result(int h, char ret) { if (ret != 'V') { int r = tmp(sp, ret, -1); out[h].a = r; push(ret, r); } else lastdef = -1; }
static int ndesc(const char *d, char *ret) { int c = 0; char t; d++; while (*d != ')') { d = dtype(d, &t); c++; } dtype(d + 1, &t); *ret = vt(t); return c; }
static int invoke(int op, int cnt, char ret) { args(cnt); int h = lastdef; out[h].op = op; result(h, ret); return h; }

static int oplen(const u8 *c, int p) {
  u8 o = c[p];
  if (o == 16 || o == 18 || (o >= 21 && o <= 25) || (o >= 54 && o <= 58) || o == 188 || o == 169) return 2;
  if (o == 17 || o == 19 || o == 20 || o == 132 || (o >= 153 && o <= 168) || (o >= 178 && o <= 184) || o == 187 || o == 189 || o == 192 || o == 193 || o == 198 || o == 199) return 3;
  if (o == 185 || o == 186 || o == 200) return 5; if (o == 197) return 4;
  if (o == 196) return c[p + 1] == 132 ? 6 : 4;
  int q = (p + 4) & ~3; if (o == 170) return q + 12 + 4 * (S4(c + q + 8) - S4(c + q + 4) + 1) - p; if (o == 171) return q + 8 + 8 * S4(c + q + 4) - p;
  return 1; }

typedef struct { const char *recipe; const char *desc; Obj **cst; } Concat;
static void indy(const u8 *c, int pc) {
  Class *k = M->cls; CP *cp = k->cp, *id = &cp[U2(c + pc + 1)]; const char *name = cp[cp[id->y].x].s, *desc = cp[cp[id->y].y].s;
  u8 *b = k->bsm; for (int i = id->x; i--;) b += 4 + 2 * U2(b + 2);
  CP *h = &cp[cp[U2(b)].y]; const char *bc = cp[cp[h->x].x].s, *bn = cp[cp[h->y].x].s; char ret; int na = ndesc(desc, &ret);
  if (strstr(bc, "StringConcatFactory")) {
    const char *p = desc + 1; char t; 
    for (int i = sp - na; i < sp; i++) { const char *q = p; p = dtype(p, &t); mat(i);   // objets : String.valueOf d'abord
      if (t == 'A' && strncmp(q, "Ljava/lang/String;", 18)) { Method *vo = findm(vm.String, sym("valueOf", -1), sym("(Ljava/lang/Object;)Ljava/lang/String;", -1));
        int r = tmp(MS + 1, 'A', i); emit(INVS, r, 1, 1)->m = vo; u16 a[8] = { st[i].r }; memcpy(emit(0, 0, 0, 0), a, 16); st[i].r = r; } }
    Concat *x = xalloc(sizeof *x); x->desc = desc; int nc = U2(b + 2) - 1;
    if (!strcmp(bn, "makeConcat")) { char *r = xalloc(na + 1); memset(r, 1, na); x->recipe = r; }
    else { x->recipe = cp[cp[U2(b + 4)].x].s; x->cst = xalloc((nc + 1) * sizeof(Obj *)); for (int i = 0; i < nc; i++) { CP *q = &cp[U2(b + 6 + 2 * i)]; x->cst[i] = intern(newstr(q->tag == 8 ? cp[q->x].s : "?")); } }
    int hh = invoke(CONCAT, na, 'A'); out[hh].p = x;
  } else if (strstr(bc, "ObjectMethods")) {              // record : délégué à java.lang.Record en Java
    Class *R = load("java/lang/Record"); char d[256]; snprintf(d, sizeof d, "(%s%s", na == 2 ? "Ljava/lang/Object;" : "", strchr(desc, ')'));
    int hh = invoke(INVSP, na, ret); out[hh].m = findm(R, name, sym(d, -1));
  } else if (strstr(bc, "SwitchBootstraps")) {
    int nl = U2(b + 2); Val *L = xalloc((nl + 1) * 2 * sizeof(Val)); L[0].i = nl;
    for (int i = 0; i < nl; i++) { int ci = U2(b + 4 + 2 * i); CP *q = &cp[ci]; Val *v = &L[1 + 2 * i]; v[0].i = q->tag;
      if (q->tag == 7 || q->tag == 107) { v[0].i = 7; v[1].p = cpclass(k, ci); } else if (q->tag == 3) v[1].i = q->i; else if (q->tag == 8) v[1].a = intern(newstr(cp[q->x].s)); }
    mat(sp - 1); mat(sp - 2); sp -= 2; def(TYPESW, 'I', st[sp].r, st[sp + 1].r)->p = L;
  } else { int hh = invoke(RINDY, na, ret); out[hh].i = id - cp; }
}

void translate(Method *m) {
  M = m; const u8 *c = m->code; CP *cp = m->cls->cp; int len = m->clen; ML = m->ml; MS = m->ms; n = cap = 0; out = 0; bpc = 0; sp = 0; lastdef = -1;
  lty = xalloc(ML + 1); alias = xalloc((ML + 1) * 2); at = xalloc((len + 1) * sizeof *at); u8 *lead = xalloc(len + 1); i32 *map = xalloc((len + 1) * 4);
  // 1) cibles de saut et type des variables locales
  u8 *arg = xalloc(ML + 1), *see = xalloc(ML + 1); { int l = 0; char t; if (!(m->flags & ACC_STATIC)) arg[l++] = 1; for (const char *p = m->desc + 1; *p != ')';) { p = dtype(p, &t); arg[l] = FPT(t) ? 2 : 1; l += t == 'J' || t == 'D' ? 2 : 1; } }
  for (int p = 0; p < len; p += oplen(c, p)) { int o = c[p], l = -1, f = 0;
    if ((o >= 153 && o <= 168) || o == 198 || o == 199) lead[p + (i16)U2(c + p + 1)] = 1; else if (o == 200) lead[p + S4(c + p + 1)] = 1;
    else if (o == 170 || o == 171) { int q = (p + 4) & ~3; lead[p + S4(c + q)] = 1; int k = o == 170 ? S4(c + q + 8) - S4(c + q + 4) + 1 : S4(c + q + 4); for (int i = 0; i < k; i++) lead[p + S4(o == 170 ? c + q + 12 + 4 * i : c + q + 12 + 8 * i)] = 1; }
    int w = 0; if (o == 196) { w = 1; o = c[p + 1]; }
    if (o >= 21 && o <= 25) { l = w ? U2(c + p + 2) : c[p + 1]; f = o == 23 || o == 24; } else if (o >= 26 && o <= 45) { l = (o - 26) & 3; f = (o - 26) / 4 == 2 || (o - 26) / 4 == 3; }
    else if (o >= 54 && o <= 58) { l = w ? U2(c + p + 2) : c[p + 1]; f = o == 56 || o == 57; } else if (o >= 59 && o <= 78) { l = (o - 59) & 3; f = (o - 59) / 4 == 2 || (o - 59) / 4 == 3; }
    else if (o == 132) l = w ? U2(c + p + 2) : c[p + 1];
    if (l >= 0) see[l] |= f ? 2 : 1; }
  int nal = 0; for (int l = 0; l < ML; l++) { int s = see[l] | arg[l]; if (s == 3) { alias[l] = ML + nal++; lty[l] = arg[l] == 2 ? 4 : 1; } }
  // lty : 0 = un seul genre (registre l) ; 1 = base entière, flottant en alias ; 4 = base flottante, entier en alias
  Tg = ML + nal; Tf = Tg + MS + 2; m->nregs = Tf + MS + 2; m->excreg = Tg; if (m->nregs < m->nslots) m->nregs = m->nslots;
  m->rfp = xalloc(m->nregs); for (int l = 0; l < ML; l++) { int s = see[l] | arg[l]; m->rfp[l] = lty[l] ? lty[l] == 4 : s == 2; if (alias[l]) m->rfp[alias[l]] = lty[l] == 1; } for (int i = 0; i < MS + 2; i++) m->rfp[Tf + i] = 1;
  for (int i = 0; i < m->nex; i++) { int h = m->ex[i].h; lead[h] = 1; if (!at[h]) at[h] = strdup("A"); }
  // 2) traduction
  int live = 1; if (m->flags & ACC_SYNC) emit(SYNCIN, 0, 0, 0);
  for (int p = 0; p < len; p += oplen(c, p)) {
    curpc = p; u8 o = c[p]; 
    if (lead[p]) { if (live) { flush(sp); target(p); } sp = 0; if (at[p]) for (char *s = at[p]; *s; s++) { push(*s, (FPT(*s) ? Tf : Tg) + sp); } live = 1; lastdef = -1; }
    map[p] = n; if (!live) continue;
    int w = 0, op1 = c[p + 1], i16o = p + (i16)U2(c + p + 1); if (o == 196) { w = 1; o = c[p + 1]; op1 = U2(c + p + 2); }
    int idx = U2(c + p + 1); Val v; v.j = 0;
    static const char LT[] = "IJFDA";
    switch (o) {
    case 0: break;
    case 1: pushc('A', v); break;
    case 2 ... 8: v.i = o - 3; pushc('I', v); break;
    case 9: case 10: v.j = o - 9; pushc('J', v); break;
    case 11 ... 13: v.f = o - 11; pushc('F', v); break;
    case 14: case 15: v.d = o - 14; pushc('D', v); break;
    case 16: v.i = (i8)op1; pushc('I', v); break;
    case 17: v.i = (i16)idx; pushc('I', v); break;
    case 18: idx = op1; /* fallthrough */
    case 19: case 20: { CP *k = &cp[idx];
      if (k->tag == 3) { v.i = k->i; pushc('I', v); } else if (k->tag == 4) { v.i = k->i; pushc('F', v); } else if (k->tag == 5) { v.j = k->j; pushc('J', v); } else if (k->tag == 6) { v.j = k->j; pushc('D', v); }
      else if (k->tag == 8) { v.a = intern(newstr(cp[k->x].s)); pushc('A', v); } else def(RCLS, 'A', 0, 'A')->i = idx; break; }
    case 21 ... 25: push(LT[o - 21], lreg(op1, LT[o - 21])); break;
    case 26 ... 45: push(LT[(o - 26) / 4], lreg((o - 26) & 3, LT[(o - 26) / 4])); break;
    case 46 ... 53: { static const u8 S[] = { 3,4,5,6,7,0,1,2 }; static const char T[] = "IJFDAIII"; bin(ALD_B + S[o - 46], T[o - 46], 0, 0); break; }
    case 54 ... 58: store(op1, LT[o - 54]); break;
    case 59 ... 78: store((o - 59) & 3, LT[(o - 59) / 4]); break;
    case 79 ... 86: { static const u8 S[] = { 3,4,5,6,7,0,1,2 }; for (int i = 1; i < 4; i++) mat(sp - i); sp -= 3; emit(AST_B + S[o - 79], st[sp + 2].r, st[sp].r, st[sp + 1].r); break; }
    case 87: sp--; break;
    case 88: sp -= st[sp - 1].t == 'J' || st[sp - 1].t == 'D' ? 1 : 2; break;
    case 89: st[sp] = st[sp - 1]; sp++; break;
    #define WIDE(e) ((e).t == 'J' || (e).t == 'D')
    case 90 ... 94: { // dup_x1, dup_x2, dup2, dup2_x1, dup2_x2 : a = groupe copié, b = groupe enjambé
      int a = (o >= 92 && !WIDE(st[sp - 1])) ? 2 : 1, s = o == 90 || o == 93 ? 1 : o == 92 ? 0 : 2; int b = s == 2 ? (WIDE(st[sp - a - 1]) ? 1 : 2) : s;
      E t[4]; memcpy(t, st + sp - a, a * sizeof(E)); memmove(st + sp - b, st + sp - a - b, (a + b) * sizeof(E)); memmove(st + sp, t, a * sizeof(E)); memcpy(st + sp - a - b, t, a * sizeof(E)); 
      sp += a; break; }
    case 95: { E x = st[sp - 1]; st[sp - 1] = st[sp - 2]; st[sp - 2] = x; break; }
    case 96: bin(IADD, 'I', IADDI, 1); break; case 97: bin(LADD, 'J', LADDI, 1); break; case 98: bin(FADD, 'F', 0, 0); break; case 99: bin(DADD, 'D', 0, 0); break;
    case 100: bin(ISUB, 'I', ISUBI, 0); break; case 101: bin(LSUB, 'J', LSUBI, 0); break; case 102: bin(FSUB, 'F', 0, 0); break; case 103: bin(DSUB, 'D', 0, 0); break;
    case 104: bin(IMUL, 'I', IMULI, 1); break; case 105: bin(LMUL, 'J', LMULI, 1); break; case 106: bin(FMUL, 'F', 0, 0); break; case 107: bin(DMUL, 'D', 0, 0); break;
    case 108: bin(IDIV, 'I', IDIVI, 0); break; case 109: bin(LDIV, 'J', LDIVI, 0); break; case 110: bin(FDIV, 'F', 0, 0); break; case 111: bin(DDIV, 'D', 0, 0); break;
    case 112: bin(IREM, 'I', IREMI, 0); break; case 113: bin(LREM, 'J', LREMI, 0); break; case 114: bin(FREM, 'F', 0, 0); break; case 115: bin(DREM, 'D', 0, 0); break;
    case 116: un(INEG, 'I'); break; case 117: un(LNEG, 'J'); break; case 118: un(FNEG, 'F'); break; case 119: un(DNEG, 'D'); break;
    case 120: bin(ISHL, 'I', ISHLI, 0); break; case 121: bin(LSHL, 'J', LSHLI, 0); break; case 122: bin(ISHR, 'I', ISHRI, 0); break; case 123: bin(LSHR, 'J', LSHRI, 0); break;
    case 124: bin(IUSHR, 'I', IUSHRI, 0); break; case 125: bin(LUSHR, 'J', LUSHRI, 0); break; case 126: bin(IAND, 'I', IANDI, 1); break; case 127: bin(LAND, 'J', LANDI, 1); break;
    case 128: bin(IOR, 'I', IORI, 1); break; case 129: bin(LOR, 'J', LORI, 1); break; case 130: bin(IXOR, 'I', IXORI, 1); break; case 131: bin(LXOR, 'J', LXORI, 1); break;
    case 132: { int l = w ? U2(c + p + 2) : op1, d = w ? (i16)U2(c + p + 4) : (i8)c[p + 2], r = lreg(l, 'I'); rename_(r, 'I'); emit(IADDI, r, r, 0)->i = d; lastdef = -1; break; }
    case 133 ... 147: { static const char T[] = "JFDIFDIJDIJFIII"; un(I2L + o - 133, T[o - 133]); break; }
    case 148 ... 152: { int q = p + 1, z = c[q]; 
      if (z >= 153 && z <= 158 && !lead[q]) { int to = q + (i16)U2(c + q + 1); z -= 153; // fusion comparaison + saut
        map[q] = n; p = q; curpc = q;
        if (o == 148) { if (st[sp - 1].k && st[sp - 1].c.j == (i32)st[sp - 1].c.j) br(LJEQI + z, 2, 1, to); else br(LJEQ + z, 2, 0, to); }
        else { int g = o == 150 || o == 152, base = o >= 151 ? DJLT : FJLT, sw = 0, f;
          if (z == 0) f = 4; else if (z == 1) f = 5;
          else if (g) f = z == 2 ? 0 : z == 3 ? 1 : z == 5 ? 2 : 3; 
          else { sw = 1; f = z == 4 ? 0 : z == 5 ? 1 : z == 3 ? 2 : 3; }
          if (sw) { E x = st[sp - 1]; st[sp - 1] = st[sp - 2]; st[sp - 2] = x; } br(base + f, 2, 0, to); }
      } else bin(LCMP + o - 148, 'I', 0, 0); break; }
    case 153 ... 158: v.i = 0; pushc('I', v); if (st[sp - 2].k) { mat(sp - 2); } br(IJEQI + o - 153, 2, 1, i16o); break;
    case 159 ... 164: br((st[sp - 1].k ? IJEQI : IJEQ) + o - 159, 2, st[sp - 1].k, i16o); break;
    case 165: case 166: br(AJEQ + o - 165, 2, 0, i16o); break;
    case 198: case 199: br(AJNULL + o - 198, 1, 0, i16o); break;
    case 167: br(JMP, 0, 0, i16o); live = 0; break;
    case 200: br(JMP, 0, 0, p + S4(c + p + 1)); live = 0; break;
    case 170: case 171: { int q = (p + 4) & ~3, ls = o == 171, k = ls ? S4(c + q + 4) : S4(c + q + 8) - S4(c + q + 4) + 1; Switch *s = xalloc(sizeof *s + 4 * k * (1 + ls)); s->n = k; s->lo = ls ? 0 : S4(c + q + 4);
      mat(sp - 1); flush(sp - 1); sp--; s->def = p + S4(c + q); target(s->def);
      for (int i = 0; i < k; i++) { if (ls) { s->t[2 * i] = S4(c + q + 8 + 8 * i); target(s->t[2 * i + 1] = p + S4(c + q + 12 + 8 * i)); } else target(s->t[i] = p + S4(c + q + 12 + 4 * i)); }
      emit(ls ? LSWITCH : TSWITCH, st[sp].r, 0, 0)->p = s; live = 0; break; }
    case 172 ... 176: mat(sp - 1); if (m->flags & ACC_SYNC) emit(SYNCOUT, 0, 0, 0); emit(RETV, st[--sp].r, 0, 0); live = 0; break;
    case 177: if (m->flags & ACC_SYNC) emit(SYNCOUT, 0, 0, 0); emit(m->isclinit ? CLDONE : RET, 0, 0, 0); live = 0; break;
    case 178 ... 181: { const char *d = cp[cp[cp[idx].y].y].s; char t; dtype(d, &t); t = vt(t);
      if (o == 178) def(RGETS, t, 0, t)->i = idx; else if (o == 180) { mat(sp - 1); int b = st[--sp].r; def(RGETF, t, b, 0)->i = idx; }
      else if (o == 179) { mat(sp - 1); emit(RPUTS, st[--sp].r, 0, t)->i = idx; } else { mat(sp - 1); mat(sp - 2); sp -= 2; emit(RPUTF, st[sp + 1].r, st[sp].r, 0)->i = idx; } break; }
    case 182 ... 185: { const char *d = cp[cp[cp[idx].y].y].s; char r; int na = ndesc(d, &r) + (o != 184);
      if (o == 184 && !strcmp(cp[cp[cp[idx].y].x].s, "sqrt") && !strcmp(cp[cp[cp[idx].x].x].s, "java/lang/Math")) { un(DSQRT, 'D'); break; }
      int h = invoke(RINV, na, r); out[h].i = idx; out[h].t = o; break; }
    case 186: indy(c, p); break;
    case 187: def(RNEW, 'A', 0, 0)->i = idx; break;
    case 188: { static const char T[] = "ZCFDBSIJ"; char b[3] = { '[', T[op1 - 4], 0 }; Class *k = load(b); un(NEWARR, 'A'); out[n - 1].k = k; break; }
    case 189: un(RNEWARR, 'A'); out[n - 1].i = idx; break;
    case 190: un(ARRLEN, 'I'); break;
    case 191: mat(sp - 1); emit(THROW, st[--sp].r, 0, 0); live = 0; break;
    case 192: mat(sp - 1); emit(RCAST, st[sp - 1].r, 0, 0)->i = idx; break;
    case 193: un(RINST, 'I'); out[n - 1].i = idx; break;
    case 194: case 195: mat(sp - 1); emit(MONIN + o - 194, st[--sp].r, 0, 0); break;
    case 197: { int h = invoke(RMULTI, c[p + 3], 'A'); out[h].i = idx; break; }
    default: fprintf(stderr, "mjvm: opcode %d non géré (%s.%s)\n", o, m->cls->name, m->name); exit(1);
    }
  }
  curpc = len; map[len] = n;
  // 3) cibles : pc bytecode -> déplacement relatif en Ins
  for (int i = 0; i < n; i++) { Ins *x = &out[i]; 
    if (x->op >= IJEQ && x->op <= JMP) x->t = map[x->t] - i;
    else if (x->op == TSWITCH || x->op == LSWITCH) { Switch *s = x->p; s->def = map[s->def] - i; for (u32 k = 0; k < s->n; k++) { i32 *t = &s->t[x->op == TSWITCH ? k : 2 * k + 1]; *t = map[*t] - i; } }
    if (HASARGS(x->op)) i += x->c; }
  m->ht = xalloc((m->nex + 1) * 4); for (int i = 0; i < m->nex; i++) m->ht[i] = map[m->ex[i].h];
  m->ins = out; m->nins = n; m->bpc = bpc;
  for (int i = 0; i <= len; i++) free(at[i]); free(at); free(lead); free(map); free(lty); free(alias); free(arg); free(see);
}

// ---- Lambdas : classe synthétique dont l'unique méthode est écrite directement en code à registres
static const char *boxn(char t) { switch (t) { case 'Z': return "java/lang/Boolean"; case 'B': return "java/lang/Byte"; case 'C': return "java/lang/Character"; case 'S': return "java/lang/Short"; case 'I': return "java/lang/Integer"; case 'J': return "java/lang/Long"; case 'F': return "java/lang/Float"; } return "java/lang/Double"; }
static const char *primn(char t) { switch (t) { case 'Z': return "boolean"; case 'B': return "byte"; case 'C': return "char"; case 'S': return "short"; case 'I': return "int"; case 'J': return "long"; case 'F': return "float"; } return "double"; }
static u8 *lfp; static int ln;
static int lnew(char t) { lfp[ln] = FPT(t); return ln++; }
static int call1(int op, Method *m, int a, char ret) { int r = lnew(ret); emit(op, r, m->nslots, 1)->m = m; u16 q[8] = { a, a }; memcpy(emit(0, 0, 0, 0), q, 16); return r; }
static int box(int r, char t) { Class *k = load(boxn(t)); char d[64]; snprintf(d, sizeof d, "(%c)L%s;", t, boxn(t)); return call1(INVSC, findm(k, sym("valueOf", -1), sym(d, -1)), r, 'A'); }
static int unbox(int r, char t) { Class *k = load(boxn(t)); char d[8] = { '(', ')', t }, nm[32]; snprintf(nm, sizeof nm, "%sValue", primn(t)); return call1(INVSP, findm(k, sym(nm, -1), sym(d, -1)), r, vt(t)); }
static int widen(int r, char f, char t) { f = vt(f); if (f == vt(t)) return r; int op = f == 'I' ? (t == 'J' ? I2L : t == 'F' ? I2F : I2D) : f == 'J' ? (t == 'F' ? L2F : L2D) : F2D; int q = lnew(t); emit(op, q, r, 0); return q; }
static char unboxed(const char *d) { for (const char *t = "ZBCSIJFD"; *t; t++) { const char *b = boxn(*t); int l = strlen(b); if (d[0] == 'L' && !strncmp(d + 1, b, l) && d[l + 1] == ';') return *t; } return 0; }
static int adapt(int r, char from, const char *inst, char to) { // conversion d'une valeur (from ; type réel inst) vers to
  if (from == 'A' && to != 'A') { char u = unboxed(inst); if (!u) u = to; return widen(unbox(r, u), u, to); }
  if (from != 'A' && to == 'A') return box(r, from);
  return from == to ? r : widen(r, from, to); }
extern void link_class(Class *), method_init(Method *);
Class *mklambda(Class *k, const char *name, const char *desc, u8 *b) {
  CP *cp = k->cp; const char *sd = cp[cp[U2(b + 4)].x].s, *idsc = cp[cp[U2(b + 8)].x].s; CP *h = &cp[U2(b + 6)], *mr = &cp[h->y]; int kind = h->x; char t, ret;
  int nc = ndesc(desc, &ret); char ifn[1024]; const char *q = strchr(desc, ')') + 2; snprintf(ifn, sizeof ifn, "%.*s", (int)strlen(q) - 1, q);
  Class *I = load(ifn), *T = cpclass(k, mr->x); if (!I || !T) return 0;
  Method *im = findm(T, cp[cp[mr->y].x].s, cp[cp[mr->y].y].s); if (!im) { throwc("java/lang/NoSuchMethodError", "%s", cp[cp[mr->y].x].s); return 0; }
  Class *L = xalloc(sizeof *L); char nm[1024]; static int serial; snprintf(nm, sizeof nm, "%s$$Lambda/%d", k->name, ++serial); L->name = sym(nm, -1); L->flags = ACC_FINAL; L->state = C_DONE; L->src = k->src;
  extern VM vm; L->super = vm.Object; memcpy(L->supers, vm.Object->supers, sizeof L->supers); L->depth = 1; L->supers[1] = L;
  L->ifs = xalloc(sizeof *L->ifs); L->ifs[0] = I; L->nifs = 1; L->nf = nc; L->fields = xalloc((nc + 1) * sizeof(Field)); const char *p = desc + 1;
  for (int i = 0; i < nc; i++) { L->fields[i].name = sym("c", 1); L->fields[i].cls = L; const char *e = dtype(p, &t); L->fields[i].desc = sym(p, e - p); p = e; }
  Method *m = L->methods = xalloc(sizeof *m); L->nm = 1; m->cls = L; m->name = name; m->desc = sd; m->flags = 1; method_init(m); link_class(L);
  // corps
  M = m; n = cap = 0; out = 0; bpc = 0; curpc = 0; lfp = xalloc(2048); ln = m->nslots; emit(NOP, 0, 0, 0);
  int isnew = kind == 8, src[256], ns = 0; char P[256]; const char *pi = im->desc + 1; int np = 0; if (kind != 6 && kind != 8) P[np++] = 'A'; while (*pi != ')') pi = dtype(pi, &P[np++]);
  int obj = -1; if (isnew) { obj = lnew('A'); emit(RNEW, obj, 0, 0)->k = T; out[n - 1].b = 1; }
  for (int i = 0; i < nc; i++) { dtype(L->fields[i].desc, &t); int r = lnew(t); emit(GETF_B + tsuf(t), r, 0, 0)->i = L->fields[i].off; src[ns] = adapt(r, t, L->fields[i].desc, P[ns]); ns++; }
  const char *ps = sd + 1, *pn = idsc + 1; int slot = 1; while (*ps != ')') { char u; const char *in = pn; ps = dtype(ps, &t); pn = dtype(pn, &u); lfp[slot] = FPT(t); if (ns < np) src[ns] = adapt(slot, t, in, P[ns]); ns++; slot += t == 'J' || t == 'D' ? 2 : 1; }
  u16 a[512] = {0}; int s = 0; if (isnew) a[s++] = obj; for (int i = 0; i < np; i++) { a[s++] = src[i]; if (P[i] == 'J' || P[i] == 'D') a[s++] = src[i]; }
  char Q, R; dtype(strchr(im->desc, ')') + 1, &Q); dtype(strchr(sd, ')') + 1, &R); if (isnew) Q = 'V';
  int r = Q == 'V' ? NOREG : lnew(Q), x = (s + 7) / 8;
  int op = im->flags & ACC_STATIC ? INVSC : isnew || kind == 7 || (im->flags & (ACC_PRIVATE | ACC_FINAL)) || (im->cls->flags & ACC_FINAL) ? INVSP : im->cls->flags & ACC_INTERFACE ? INVI : INVV;
  Ins *c = emit(op, r, s, x); if (op == INVI) { ICall *ic = xalloc(sizeof *ic); ic->im = im; c->p = ic; } else c->m = im;
  for (int i = 0; i < x; i++) memcpy(emit(0, 0, 0, 0), a + i * 8, 16);
  if (R == 'V') emit(RET, 0, 0, 0); else if (isnew) emit(RETV, obj, 0, 0);
  else { const char *rd = strchr(Q == 'A' ? im->desc : idsc, ')') + 1; if (Q == 'A' && R != 'A' && !unboxed(rd)) rd = strchr(idsc, ')') + 1; emit(RETV, adapt(r, Q, rd, R), 0, 0); }
  m->ins = out; m->nins = n; m->bpc = bpc; m->nregs = ln; m->rfp = lfp; m->ht = xalloc(4); return L;
}
