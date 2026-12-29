// JIT WebAssembly : une méthode chaude -> un module WASM d'une fonction f(R, entrée), ajoutée à la table de la VM.
// Mêmes règles que le JIT x86 : l'état vit dans le cadre Java, on peut sortir à toute instruction.
// Une sortie renvoie un code != 2 ; chaque appelant JIT le propage, ce qui vide la pile WASM.
#include "jvm.h"
#ifdef JIT_WASM
#include "ir.h"
__attribute__((import_module("env"), import_name("jit"))) int js_jit(const u8 *, int); // renvoie l'indice de table, 0 si refus
typedef int (*Fn)(Val *, int);
static u8 *w; static int wn, wc;
static void b(int x) { if (wn == wc) w = realloc(w, wc = wc ? wc * 2 : 65536); w[wn++] = x; }
static void ul(u32 x) { do { b((x & 127) | (x > 127 ? 128 : 0)); } while (x >>= 7); }
static void sl(i64 x) { for (;;) { int c = x & 127; x >>= 7; if ((x == 0 && !(c & 64)) || (x == -1 && (c & 64))) { b(c); return; } b(c | 128); } }
enum { IF = 4, ELSE, BLOCK = 2, LOOP = 3, END = 0xB, BR, BRIF, RETURN = 0xF, CALL, CALLI, GET = 0x20, SET, TEE, EQZ = 0x45, IEQ, INE, ILT, ILTU, IGT, IGTU, ILE, ILEU, IGE, IGEU, LEQZ, LEQ, LNE, LLT, LGT = 0x55, LLE = 0x57, LGE = 0x59, FEQ = 0x5B, DEQ = 0x61, ADD = 0x6A, SUB };
enum { L_R, L_E, L_B, L_CNT, L_T, L_U, L_J, L_FIX };          // paramètres, base du cadre - 24, compteur de boucle, temporaires
enum { F_SLOW, F_MISS, F_TICK, F_SELF };
#define TICK 20000
#define MAXDEPTH 1000                                         // la pile du navigateur est courte : au-delà, retour à l'interpréteur
static int depth_;                                            // structures ouvertes
static void con(i32 v) { b(0x41); sl(v); }
static void get(int l) { b(GET); ul(l); } static void set(int l) { b(SET); ul(l); }
static void mem(int op, u32 off) { static const u8 al[] = { [0x28] = 2, [0x29] = 3, [0x2A] = 2, [0x2B] = 3, [0x2C] = 0, [0x2D] = 0, [0x2E] = 1, [0x2F] = 1, [0x36] = 2, [0x37] = 3, [0x38] = 2, [0x39] = 3, [0x3A] = 0, [0x3B] = 1 }; b(op); ul(al[op]); ul(off); }
static void ldg(void *p) { con(0); mem(0x28, (u32)p); }       // variable globale de la VM, i32
static void open_(int k, int t) { b(k); b(t); depth_++; } static void close_(void) { b(END); depth_--; }
// ---- Registres typés : un registre virtuel peut servir en I, J, F, D => une variable locale WASM par type
static int *tid, *tl, nt, W; static struct { int v; char t; } tv[8192]; static u64 *lin, *lout, *written; static u8 *hdr, *isext, *seen, *nnv;
static int ti(char t) { return t == 'J' ? 1 : t == 'F' ? 2 : t == 'D' ? 3 : 0; }
static int id(int v, char t) { int *p = &tid[v * 4 + ti(t)]; if (*p < 0) { tv[nt].v = v; tv[nt].t = "IJFD"[ti(t)]; *p = nt++; } return *p; }
static int L(int v, char t) { return tl[id(v, t)]; }
static const u8 LDOP[] = { 0x28, 0x29, 0x2A, 0x2B }, STOP[] = { 0x36, 0x37, 0x38, 0x39 };
static u32 off(int v) { return 24 + home[v] * 8; }
static void rd(int v, char t) { get(L(v, t)); } static void wr(int v, char t) { set(L(v, t)); nnv[v] = 0; }
#define HAS(s, k) ((s)[(k) >> 6] >> ((k) & 63) & 1)
#define FORSET(k, s) for (int k = 0; k < nt; k++) if (HAS(s, k))
static void spill(u64 *s) { FORSET(k, s) if (HAS(written, k)) { get(L_B); get(tl[k]); mem(STOP[ti(tv[k].t)], off(tv[k].v)); } }
static const char SFX[] = "IIIIJFDA";
static char RT(Ins *i) { Method *m = i->op == INVI ? ((ICall *)i->p)->im : i->m; return m->ret; }
// types des opérandes a, b, c
static void ty(int n, char *t) { Ins *x = &I[n]; int o = x->op; t[0] = t[1] = t[2] = 'I';
  if (o == MOV || o == LDC || o == GETS || o == PUTS) t[0] = t[1] = x->c;
  else if (o >= LADD && o <= LXOR) { t[0] = t[1] = 'J'; t[2] = o >= LSHL && o <= LUSHR ? 'I' : 'J'; } else if (o >= LADDI && o <= LXORI) t[0] = t[1] = 'J';
  else if (o >= FADD && o <= FREM) t[0] = t[1] = t[2] = 'F'; else if (o >= DADD && o <= DREM) t[0] = t[1] = t[2] = 'D';
  else if (o == LNEG) t[0] = t[1] = 'J'; else if (o == FNEG) t[0] = t[1] = 'F'; else if (o == DNEG || o == DSQRT) t[0] = t[1] = 'D';
  else if (o >= I2L && o <= I2S) { memcpy(t, &"JIFIDIIJFJDJIFJFDFIDJDFDIIIIII"[(o - I2L) * 2], 2); }
  else if (o == LCMP) t[1] = t[2] = 'J'; else if (o == FCMPL || o == FCMPG) t[1] = t[2] = 'F'; else if (o == DCMPL || o == DCMPG) t[1] = t[2] = 'D';
  else if (o >= LJEQ && o <= LJLEI) t[0] = t[1] = 'J'; else if (o >= FJLT && o <= FJNE) t[0] = t[1] = 'F'; else if (o >= DJLT && o <= DJNE) t[0] = t[1] = 'D';
  else if (o >= ALD_B && o <= ALD_A) t[0] = SFX[o - ALD_B]; else if (o >= AST_B && o <= AST_A) t[0] = SFX[o - AST_B]; else if (o >= GETF_B && o <= GETF_A) t[0] = SFX[o - GETF_B]; else if (o >= PUTF_B && o <= PUTF_A) t[0] = SFX[o - PUTF_B];
  else if (o >= INVS && o <= INVI) t[0] = RT(x); else if (o == RETV) t[0] = M->ret;
  else if (o == RPUTS) t[0] = x->c; else if (o == RPUTF) { CP *cp = cx[ctx[n]].m->cls->cp; char c; dtype(cp[cp[cp[x->i].y].y].s, &c); t[0] = vt(c); } }
static void argt(int n, char *t) { // type de chaque case d'argument, 0 = seconde moitié
  Ins *x = &I[n]; int k = 0; char c; const char *p; memset(t, 0, x->b + 1); if (x->op == MULTI || x->op == RMULTI) { memset(t, 'I', x->b); return; }
  if (x->op >= INVS && x->op <= INVI) { Method *m = x->op == INVI ? ((ICall *)x->p)->im : x->m; if (!(m->flags & ACC_STATIC)) t[k++] = 'A'; p = m->desc + 1; while (*p != ')') { p = dtype(p, &c); t[k] = vt(c); k += c == 'J' || c == 'D' ? 2 : 1; } return; }
  if (x->op == RINV || x->op == INVSC || x->op == RINDY) { CP *cp = cx[ctx[n]].m->cls->cp; if (x->op == INVSC) { p = x->m->desc; if (!(x->m->flags & ACC_STATIC)) t[k++] = 'A'; } else { p = cp[cp[cp[x->i].y].y].s; if (x->op == RINV && x->t != 184) t[k++] = 'A'; } for (p++; *p != ')';) { p = dtype(p, &c); t[k] = vt(c); k += c == 'J' || c == 'D' ? 2 : 1; } return; }
  if (x->op == CONCAT) { p = ((const char **)x->p)[1] + 1; while (*p != ')') { p = dtype(p, &c); t[k] = vt(c); k += c == 'J' || c == 'D' ? 2 : 1; } return; }
  if (x->op == MKLAM) { for (int i = 0; i < x->k->nf; i++) { c = *x->k->fields[i].desc; t[k] = vt(c); k += c == 'J' || c == 'D' ? 2 : 1; } return; } }
static void uses(int i, int *def, int *u, int *n) { Ins *x = &I[i]; char t[3], *at = 0; const char *f = opfmt[x->op]; *def = -1; *n = 0; ty(i, t);
  if (f[0] == 'd' && x->a != NOREG) *def = id(x->a, t[0]); if (f[0] == 'u') u[(*n)++] = id(x->a, t[0]); if (f[1] == 'u') u[(*n)++] = id(x->b, t[1]); if (f[2] == 'u') u[(*n)++] = id(x->c, t[2]);
  if (HASARGS(x->op)) { at = malloc(x->b + 2); argt(i, at); u16 *a = (u16 *)(x + 1); for (int k = 0; k < x->b; k++) if (at[k]) u[(*n)++] = id(a[k], at[k]); free(at); }
  if ((x->op == SYNCIN || x->op == SYNCOUT) && !(M->flags & ACC_STATIC)) u[(*n)++] = id(0, 'A'); }

static void frames(int c) { if (!c) return; int u = cx[c].up, h = 24 + cx[c].base * 8; frames(u); get(L_B); con((u32)cx[c].at); mem(0x36, 24 + cx[u].base * 8 - 16); get(L_B); con((u32)cx[c].m); mem(0x36, h - 24); get(L_B); get(L_R); con(cx[u].base * 8); b(ADD); mem(0x36, h - 8); }
static void stg(void *p, i32 v) { con(0); con(v); mem(0x36, (u32)p); }
static void leave(int i) { int c = ctx[i]; if (c) stg(&vm.outer, (u32)M); con(0); get(L_R); if (c) { con(cx[c].base * 8); b(ADD); } mem(0x36, (u32)&vm.R); stg(&vm.pc, (u32)org[i]); con(0); b(RETURN); }
static void out(int i) { spill(lin + i * W); frames(ctx[i]); leave(i); }                       // sortie vers l'interpréteur
static void outif(int i) { open_(IF, 0x40); out(i); close_(); }                              // condition au sommet
static void slow(int i) { spill(lin + i * W); frames(ctx[i]); get(L_R); con(cx[ctx[i]].base * 8); b(ADD); con((u32)org[i]); b(CALL); ul(F_SLOW); open_(IF, 0x40); leave(i); close_();
  char t[3]; ty(i, t); if (opfmt[I[i].op][0] == 'd' && I[i].a != NOREG) { get(L_B); mem(LDOP[ti(t[0])], off(I[i].a)); wr(I[i].a, t[0]); } }
static void chk(int v, int i) { if (nnv[v]) return; rd(v, 'A'); b(EQZ); outif(i); nnv[v] = 1; }
static u8 *cond;                                                // empile la condition d'un saut
static void jcond(int i) { Ins *x = &I[i]; int o = x->op; (void)cond;
  static const u8 CI[] = { IEQ, INE, ILT, IGE, IGT, ILE }, CJ[] = { LEQ, LNE, LLT, LGE, LGT, LLE };
  if (o >= IJEQ && o <= IJLE) { rd(x->a, 'I'); rd(x->b, 'I'); b(CI[o - IJEQ]); } else if (o >= IJEQI && o <= IJLEI) { rd(x->a, 'I'); con(x->i); b(CI[o - IJEQI]); }
  else if (o >= LJEQ && o <= LJLE) { rd(x->a, 'J'); rd(x->b, 'J'); b(CJ[o - LJEQ]); } else if (o >= LJEQI && o <= LJLEI) { rd(x->a, 'J'); b(0x42); sl(x->i); b(CJ[o - LJEQI]); }
  else if (o >= FJLT && o <= DJNE) { int d = o >= DJLT, k = o - (d ? DJLT : FJLT), e = d ? DEQ : FEQ; char t = d ? 'D' : 'F'; rd(x->a, t); rd(x->b, t); b(e + (k < 2 ? 2 : k < 4 ? 4 : 0)); if (k & 1) b(EQZ); }
  else if (o == AJEQ || o == AJNE) { rd(x->a, 'A'); rd(x->b, 'A'); b(o == AJEQ ? IEQ : INE); } else { rd(x->a, 'A'); if (o == AJNULL) b(EQZ); } }

// ---- Structures : blocs (sauts avant) et boucles, imbriqués en élargissant les intervalles
typedef struct { int s, e, loop; } Sc; static Sc *sc; static int nsc, csc, stk[4096], sp;      // [s, e) ; e = cible d'un bloc
static int addsc(int s, int e, int loop) { for (int i = 0; i < nsc; i++) if (sc[i].loop == loop && (loop ? sc[i].s == s : sc[i].e == e)) { if (loop) { if (e > sc[i].e) sc[i].e = e; } else if (s < sc[i].s) sc[i].s = s; return i; }
  if (nsc == csc) sc = realloc(sc, (csc = csc ? csc * 2 : 64) * sizeof *sc); sc[nsc] = (Sc){ s, e, loop }; return nsc++; }
static int nest(void) { for (int ch = 1, it = 0; ch; ) { ch = 0; if (++it > 200) return 0; for (int i = 0; i < nsc; i++) for (int j = 0; j < nsc; j++) { Sc *a = &sc[i], *c = &sc[j]; if (!(a->s < c->s && c->s < a->e && a->e < c->e)) continue; // chevauchement a puis c
        if (c->loop) { if (!a->loop) return 0; a->e = c->e; } else c->s = a->s; ch = 1; } }
  for (int i = 0; i < nsc; i++) for (int j = 0; j < nsc; j++) if (!sc[i].loop && sc[j].loop && sc[i].s < sc[j].s && sc[i].e > sc[j].s && sc[i].e < sc[j].e) return 0; return 1; }
static int cmpsc(const void *x, const void *y) { const Sc *a = x, *c = y; return a->s != c->s ? a->s - c->s : a->e != c->e ? c->e - a->e : a->loop - c->loop; }
static int target(int t, int back) { for (int k = sp - 1; k >= 0; k--) { Sc *s = &sc[stk[k]]; if (back ? s->loop && s->s == t : !s->loop && s->e == t) return depth_ - 1 - k; } return -1; } // profondeur de br ; les IF ouverts s'ajoutent
static int bad; static void jump(int op, int i, int t) { int d = target(t, t <= i); if (d < 0) { bad = 1; d = 0; } b(op); ul(d); }

static void call(int i, int nx) { Ins *x = &I[i]; Ctx *q = &cx[ctx[i]]; u16 *a = (u16 *)(x + 1); int rb = q->base * 8, o = rb + (q->m->nregs + FHS) * 8; char *at = malloc(x->b + 2); argt(i, at);
  if (x->op != INVS) chk(a[0], i);
  get(L_R); con(o); b(ADD); ldg(&vm.limit); b(IGTU); ldg(&vm.depth); con(MAXDEPTH); b(IGE); b(0x72); outif(i);
  frames(ctx[i]); u64 *s = calloc(W, 8); memcpy(s, lout + i * W, W * 8); if (x->a != NOREG && RT(x) != 'V') { int d = id(x->a, RT(x)); s[d >> 6] &= ~(1ull << (d & 63)); }
  Ins *or = org[i]; for (int c = ctx[i];; or = cx[c].at, c = cx[c].up) if (!c) { int bc = M->bpc[or - M->ins]; for (int h = 0; h < M->nex; h++) if (bc >= M->ex[h].s && bc < M->ex[h].e) for (int k = 0; k < W; k++) s[k] |= lin[map0[M->ht[h]] * W + k]; break; }
  if (x->op == INVI) for (int k = 0; k < W; k++) s[k] |= lin[i * W + k]; int ex = tid[M->excreg * 4]; if (M->nex && ex >= 0 && !HAS(lin + i * W, ex)) s[ex >> 6] &= ~(1ull << (ex & 63)); spill(s); free(s);
  for (int k = 0; k < x->b; k++) if (at[k]) { get(L_B); rd(a[k], at[k]); mem(STOP[ti(at[k])], 24 + o + k * 8); }
  // méthode visée dans L_T
  int self = x->op == INVS && x->m == M;
  if (x->op == INVV) { rd(a[0], 'A'); mem(0x28, 0); mem(0x28, offsetof(Class, vt)); mem(0x28, x->m->vidx * 4); set(L_T); }
  else if (x->op == INVI) { ICall *ic = x->p; int n = ic->n < 1 ? 1 : ic->n > 4 ? 4 : ic->n; con(0); set(L_T); rd(a[0], 'A'); mem(0x28, 0); set(L_U); for (int k = 0; k < n; k++) { get(L_U); ldg(&ic->e[k].k); b(IEQ); open_(IF, 0x40); ldg(&ic->e[k].m); set(L_T); if (k < n - 1) b(ELSE); }
    for (int k = 0; k < n; k++) close_(); get(L_T); b(EQZ); open_(IF, 0x40); get(L_R); con(rb); b(ADD); con((u32)org[i]); b(CALL); ul(F_MISS); open_(IF, 0x40); leave(i); close_(); ldg(&vm.ret); set(L_T); close_(); }
  else { con((u32)x->m); set(L_T); }
  get(L_B); con((u32)org[i]); mem(0x36, 24 + rb - 16); get(L_B); get(L_R); con(rb); b(ADD); mem(0x36, 24 + o - 8); get(L_B); get(L_T); mem(0x36, 24 + o - 24);
  con(0); ldg(&vm.depth); con(1); b(ADD); mem(0x36, (u32)&vm.depth);
  get(L_R); con(o); b(ADD); con(0); if (self) { b(CALL); ul(F_SELF); } else { get(L_T); mem(0x28, 0); b(CALLI); ul(0); ul(0); }
  b(TEE); ul(L_U); con(2); b(INE); open_(IF, 0x40); get(L_U); b(RETURN); close_(); con(0); ldg(&vm.depth); con(1); b(SUB); mem(0x36, (u32)&vm.depth);
  if (x->a != NOREG && RT(x) != 'V') { char r = RT(x); con(0); mem(LDOP[ti(r)], (u32)&vm.ret); wr(x->a, r); } free(at); (void)nx; }

static void divi(int i, int J, int rem, int imm) { Ins *x = &I[i]; char t = J ? 'J' : 'I'; int op = (J ? 0x7F : 0x6D) + (rem ? 2 : 0);
  if (imm) { rd(x->b, t); if (x->i == -1) { if (rem) { b(0x1A); if (J) { b(0x42); sl(0); } else con(0); } else { if (J) { b(0x42); sl(-1); b(0x7E); } else { con(-1); b(0x6C); } } } else { if (J) { b(0x42); sl(x->i); } else con(x->i); b(op); } wr(x->a, t); return; }
  rd(x->c, t); b(J ? LEQZ : EQZ); outif(i); if (rem) { rd(x->b, t); rd(x->c, t); b(op); wr(x->a, t); return; }
  rd(x->c, t); if (J) { b(0x42); sl(-1); b(LEQ); } else { con(-1); b(IEQ); } open_(IF, J ? 0x7E : 0x7F); if (J) { b(0x42); sl(0); } else con(0); rd(x->b, t); b(J ? 0x7D : 0x6B); b(ELSE); rd(x->b, t); rd(x->c, t); b(op); close_(); wr(x->a, t); }
static void elt(int i, int sh) { Ins *x = &I[i]; chk(x->b, i); rd(x->c, 'I'); rd(x->b, 'A'); mem(0x28, offsetof(Obj, len)); b(IGEU); outif(i); (void)sh; }
static void addr(Ins *x, int sh) { rd(x->b, 'A'); rd(x->c, 'I'); if (sh) { con(sh); b(0x74); } b(ADD); }

static void emit1(int i, int nx) {
  static const u8 SH[] = { 0, 1, 1, 2, 3, 2, 3, 2 }, LO[] = { 0x2C, 0x2F, 0x2E, 0x28, 0x29, 0x2A, 0x2B, 0x28 }, SO[] = { 0x3A, 0x3B, 0x3B, 0x36, 0x37, 0x38, 0x39, 0x36 };
  Ins *x = &I[i]; int o = x->op; char t[3]; ty(i, t);
  #define BINOP(op) { rd(x->b, t[1]); rd(x->c, t[2]); b(op); wr(x->a, t[0]); return; }
  #define UN(op) { rd(x->b, t[1]); b(op); wr(x->a, t[0]); return; }
  switch (o) {
  case NOP: return;
  case MOV: { int n = nnv[x->b]; if (x->a != x->b) { rd(x->b, t[0]); wr(x->a, t[0]); nnv[x->a] = n; } return; }
  case LDC: if (t[0] == 'J') { b(0x42); sl(x->j); } else if (t[0] == 'F') { b(0x43); for (int k = 0; k < 4; k++) b(x->u >> 8 * k & 255); } else if (t[0] == 'D') { b(0x44); for (int k = 0; k < 8; k++) b(x->u >> 8 * k & 255); } else con(x->i); wr(x->a, t[0]); return;
  case IADD: BINOP(0x6A) case ISUB: BINOP(0x6B) case IMUL: BINOP(0x6C) case IAND: BINOP(0x71) case IOR: BINOP(0x72) case IXOR: BINOP(0x73) case ISHL: BINOP(0x74) case ISHR: BINOP(0x75) case IUSHR: BINOP(0x76)
  case LADD: BINOP(0x7C) case LSUB: BINOP(0x7D) case LMUL: BINOP(0x7E) case LAND: BINOP(0x83) case LOR: BINOP(0x84) case LXOR: BINOP(0x85)
  case LSHL: case LSHR: case LUSHR: rd(x->b, 'J'); rd(x->c, 'I'); b(0xAC); b(0x86 + o - LSHL); wr(x->a, 'J'); return;
  case IADDI ... IXORI: if (o == IDIVI || o == IREMI) { divi(i, 0, o == IREMI, 1); return; } { static const u8 K[] = { 0x6A, 0x6B, 0x6C, 0, 0, 0x74, 0x75, 0x76, 0x71, 0x72, 0x73 }; rd(x->b, 'I'); con(x->i); b(K[o - IADDI]); wr(x->a, 'I'); return; }
  case LADDI ... LXORI: if (o == LDIVI || o == LREMI) { divi(i, 1, o == LREMI, 1); return; } { static const u8 K[] = { 0x7C, 0x7D, 0x7E, 0, 0, 0x86, 0x87, 0x88, 0x83, 0x84, 0x85 }; rd(x->b, 'J'); b(0x42); sl(x->i); b(K[o - LADDI]); wr(x->a, 'J'); return; }
  case IDIV: divi(i, 0, 0, 0); return; case IREM: divi(i, 0, 1, 0); return; case LDIV: divi(i, 1, 0, 0); return; case LREM: divi(i, 1, 1, 0); return;
  case FADD ... FDIV: BINOP(0x92 + o - FADD) case DADD ... DDIV: BINOP(0xA0 + o - DADD)
  case INEG: con(0); rd(x->b, 'I'); b(0x6B); wr(x->a, 'I'); return; case LNEG: b(0x42); sl(0); rd(x->b, 'J'); b(0x7D); wr(x->a, 'J'); return; case FNEG: UN(0x8C) case DNEG: UN(0x9A) case DSQRT: UN(0x9F)
  case I2L: UN(0xAC) case I2F: UN(0xB2) case I2D: UN(0xB7) case L2I: UN(0xA7) case L2F: UN(0xB4) case L2D: UN(0xB9) case F2D: UN(0xBB) case D2F: UN(0xB6) case I2B: UN(0xC0) case I2S: UN(0xC1) case I2C: rd(x->b, 'I'); con(65535); b(0x71); wr(x->a, 'I'); return;
  case F2I: case D2I: case F2L: case D2L: rd(x->b, t[1]); b(0xFC); b(o == F2I ? 0 : o == D2I ? 2 : o == F2L ? 4 : 6); wr(x->a, t[0]); return; // troncature saturante = règles Java
  case LCMP: rd(x->b, 'J'); rd(x->c, 'J'); b(LGT); rd(x->b, 'J'); rd(x->c, 'J'); b(LLT); b(SUB); wr(x->a, 'I'); return;
  case FCMPL: case DCMPL: { int e = o == DCMPL ? DEQ : FEQ; rd(x->b, t[1]); rd(x->c, t[1]); b(e + 5); rd(x->b, t[1]); rd(x->c, t[1]); b(e + 3); b(ADD); con(1); b(SUB); wr(x->a, 'I'); return; }
  case FCMPG: case DCMPG: { int e = o == DCMPG ? DEQ : FEQ; con(1); rd(x->b, t[1]); rd(x->c, t[1]); b(e + 4); b(SUB); rd(x->b, t[1]); rd(x->c, t[1]); b(e + 2); b(SUB); wr(x->a, 'I'); return; }
  case IJEQ ... AJNNULL: jcond(i); jump(BRIF, i, i + x->t); if (o == AJNULL) nnv[x->a] = 1; return;
  case JMP: if (i + x->t != nx) jump(BR, i, i + x->t); return;
  case TSWITCH: { Switch *s = x->p; rd(x->a, 'I'); con(s->lo); b(SUB); b(0x0E); ul(s->n); for (u32 k = 0; k <= s->n; k++) { int g = i + (k < s->n ? s->t[k] : s->def), d = target(g, g <= i); if (d < 0) bad = 1, d = 0; ul(d); } return; }
  case LSWITCH: { Switch *s = x->p; for (u32 k = 0; k < s->n; k++) { rd(x->a, 'I'); con(s->t[2 * k]); b(IEQ); jump(BRIF, i, i + s->t[2 * k + 1]); } jump(BR, i, i + s->def); return; }
  case ARRLEN: chk(x->b, i); rd(x->b, 'A'); mem(0x28, offsetof(Obj, len)); wr(x->a, 'I'); return;
  case ALD_B ... ALD_A: { int k = o - ALD_B; elt(i, 0); addr(x, SH[k]); mem(LO[k], DATA); wr(x->a, t[0]); return; }
  case AST_B ... AST_D: { int k = o - AST_B; elt(i, 0); addr(x, SH[k]); rd(x->a, t[0]); mem(SO[k], DATA); return; }
  case AST_A: elt(i, 0); rd(x->a, 'A'); b(EQZ); open_(IF, 0x7F); con(1); b(ELSE); rd(x->b, 'A'); mem(0x28, 0); mem(0x28, offsetof(Class, elem)); b(TEE); ul(L_T); rd(x->a, 'A'); mem(0x28, 0); b(IEQ); get(L_T); con((u32)vm.Object); b(IEQ); b(0x72); close_(); open_(IF, 0x40); addr(x, 2); rd(x->a, 'A'); mem(0x36, DATA); b(ELSE); slow(i); close_(); return;
  case GETF_B ... GETF_A: { int k = o - GETF_B; chk(x->b, i); rd(x->b, 'A'); mem(LO[k], x->i); wr(x->a, t[0]); return; }
  case PUTF_B ... PUTF_A: { int k = o - PUTF_B; chk(x->b, i); rd(x->b, 'A'); rd(x->a, t[0]); mem(SO[k], x->i); return; }
  case GETS: con(0); mem(LDOP[ti(t[0])], (u32)x->p); wr(x->a, t[0]); return; case PUTS: con(0); rd(x->a, t[0]); mem(STOP[ti(t[0])], (u32)x->p); return;
  case NEW: { extern int sizeclass(u32, u32 *); u32 z; if (x->k->isize <= 32768) { Run *r = &vm.run[sizeclass(x->k->isize, &z)]; ldg(&r->cur); b(TEE); ul(L_T); con(z); b(ADD); b(TEE); ul(L_U); ldg(&r->end); b(ILEU); open_(IF, 0x40); con(0); get(L_U); mem(0x36, (u32)&r->cur); get(L_T); con((u32)x->k); mem(0x36, 0); get(L_T); ldg(&vm.epoch); mem(0x36, offsetof(Obj, lw)); get(L_T); wr(x->a, 'A'); b(ELSE); slow(i); close_(); } else slow(i); nnv[x->a] = 1; return; }
  case INST: case CAST: { Class *k = x->k; int v = o == INST ? x->b : x->a; if (k->flags & ACC_INTERFACE || k->elem || k->depth > 7) { if (o == INST) { slow(i); return; } rd(v, 'A'); open_(IF, 0x40); rd(v, 'A'); mem(0x28, 0); con((u32)k); b(INE); open_(IF, 0x40); slow(i); close_(); close_(); return; }
    rd(v, 'A'); open_(IF, 0x7F); rd(v, 'A'); mem(0x28, 0); mem(0x28, offsetof(Class, supers) + 4 * k->depth); con((u32)k); b(IEQ); b(ELSE); con(o == CAST); close_(); if (o == INST) wr(x->a, 'I'); else { b(EQZ); outif(i); } return; }
  case GCHK: chk(x->a, i); return;
  case GUARD: chk(x->a, i); rd(x->a, 'A'); mem(0x28, 0); con((u32)x->p); b(INE); jump(BRIF, i, i + x->b); return;
  case GUARDV: chk(x->a, i); rd(x->a, 'A'); mem(0x28, 0); mem(0x28, offsetof(Class, vt)); mem(0x28, x->m->vidx * 4); con((u32)x->m); b(INE); jump(BRIF, i, i + x->b); return;
  case INVS: case INVSP: case INVV: case INVI: call(i, nx); return;
  case RETV: con(0); rd(x->a, t[0]); mem(STOP[ti(t[0])], (u32)&vm.ret); /* fallthrough */ case RET: con(2); b(RETURN); return;
  case FREM: case DREM: case NEWARR: case CONCAT: case MKLAM: case MONIN: case MONOUT: case SYNCIN: case SYNCOUT: case TYPESW: slow(i); return;
  default: out(i); return; } }

__attribute__((export_name("jslow"))) int jslow(Val *R, Ins *pc) { switch (pc->op) { case NEW: case NEWARR: case CONCAT: case MKLAM: case MULTI: if (vm.gcbytes > vm.gclimit) return 1; }
  FPC(R) = pc; vm.R = R; if (slowop(R, pc)) { vm.exc = 0; return 1; } return 0; }
__attribute__((export_name("jmiss"))) int jmiss(Val *R, Ins *pc) { vm.ret.p = icfind(pc->p, R[*(u16 *)(pc + 1)].a->cls); return !vm.ret.p; }
int jtick(void); __attribute__((export_name("jtick"))) int jtick_(void) { return jtick(); }
static int wstub(Val *R, int e) { vm.R = R; return 1; }
static int wnative(Val *nR, int e) { Method *m = FM(nR); vm.R = FPREV(nR); vm.ret = m->fn(nR); return vm.exc || vm.resched ? 3 : 2; }
static int pending;
void *jit_addr(Method *m, u32 o) { pending = o - 1; return m->jcode; }
int jit_enter(void *code, Val *R) { int e = pending; pending = 0; vm.depth = 0; Val *up = FPREV(R); int r = ((Fn)code)(R, e); if (r == 2) vm.R = up; return r; }
int jit_init(void) { jstub_enter = (u8 *)wstub; jstub_native = (u8 *)wnative; return 1; }

static int unresolved(int o) { return o >= RGETF; }
static void sect(int id, int at) { u8 t[5]; int n = wn - at, k = 0; u32 x = n; do { t[k++] = (x & 127) | (x > 127 ? 128 : 0); } while (x >>= 7); for (int i = 0; i <= k; i++) b(0); memmove(w + at + k + 1, w + at, n); w[at] = id; memcpy(w + at + 1, t, k); } // insère identifiant et taille

int jit_compile(Method *m) {
  M = m; m->exits = 0; N = 0; pending = 0; if (m->jmap) { m->hot = HOT + 1; if (m->gen < 16) m->gen++; }
  if (!m->nojit && !m->isclinit && m->nins <= 3000 && m->nregs <= 900) { cx[0] = (Ctx){ m }; nv = 0; vregs(0); ncx = 1; budget_ = 700; free(map0); map0 = 0; expand(0, NOREG); }
  if (!N) goto fail;
  tid = malloc(nv * 16); memset(tid, -1, nv * 16); nt = 0; nsc = 0; bad = 0; isext = xalloc(N + 1); seen = xalloc(N + 1); hdr = xalloc(N + 1); nnv = xalloc(nv + 1); u32 *jm = xalloc((m->nins + 1) * 4);
  int def, nu, *us = malloc(70000 * sizeof(int)), *work = malloc((N + 1) * sizeof(int)), nw = 0, *ent = malloc((m->nins + 2) * sizeof(int)), ne = 0; written = lin = lout = 0; tl = 0; int ok = 0;
  for (int i = 0; i < N; i++) if (HASARGS(I[i].op)) for (int k = I[i].c; k--;) isext[++i] = 1;
  #define NX(i) ((i) + 1 + (HASARGS(I[i].op) ? I[i].c : 0))
  #define SUCC(i, F) { Ins *x_ = &I[i]; int o_ = x_->op; if (o_ >= IJEQ && o_ <= JMP) F((i) + x_->t) else if (o_ == GUARD || o_ == GUARDV) F((i) + x_->b) else if (o_ == TSWITCH || o_ == LSWITCH) { Switch *s_ = x_->p; F((i) + s_->def) for (u32 k_ = 0; k_ < s_->n; k_++) F((i) + s_->t[o_ == TSWITCH ? k_ : 2 * k_ + 1]) } }
  #define FALLS(i) (!(I[i].op == JMP || I[i].op == TSWITCH || I[i].op == LSWITCH || I[i].op == RET || I[i].op == RETV || I[i].op == THROW || unresolved(I[i].op)))
  // code atteignable. Une instruction non résolue est une sortie définitive : après elle, seuls les points d'entrée comptent
  #define VISIT(t) { int q_ = (t); if (!seen[q_]) { seen[q_] = 1; work[nw++] = q_; } }
  VISIT(0) for (int i = 0; i < m->nins; i++) { Ins *x = &m->ins[i]; if (x->op >= INVS && x->op <= INVI) VISIT(map0[i + 1 + x->c]) if (HASARGS(x->op)) i += x->c; }
  while (nw) { int i = work[--nw]; SUCC(i, VISIT) if (FALLS(i)) VISIT(NX(i)) }
  // boucles et blocs
  for (int i = 0; i < N; i++) if (seen[i]) { 
    #define SCOPE(t) { int q_ = (t); if (q_ <= i) { hdr[q_] = 1; addsc(q_, NX(i), 1); } else addsc(i, q_, 0); }
    SUCC(i, SCOPE) }
  if (!nest()) goto done;
  // entrées : début, puis en-têtes de boucle et retours d'appel hors de toute boucle
  for (int i = 0; i < m->nins; i++) { Ins *x = &m->ins[i]; int c = x->op >= INVS && x->op <= INVI, r = c ? i + 1 + x->c : i, p = map0[r]; if ((c || (hdr[p] && !ctx[p])) && ne < 40 && !jm[r] && seen[p] && r) { int in = 0; for (int k = 0; k < nsc; k++) in |= sc[k].loop && sc[k].s < p && p < sc[k].e; if (!in) { ent[ne++] = p; jm[r] = ne + 1; } } if (HASARGS(x->op)) i += x->c; }
  for (int k = 0; k < ne; k++) addsc(-1, ent[k], 0); if (!nest()) goto done; qsort(sc, nsc, sizeof *sc, cmpsc);
  // vivacité sur registres typés
  for (int i = 0; i < N; i++) { if (isext[i]) continue; uses(i, &def, us, &nu); if (nt > 8000) goto done; } if (m->nex) id(m->excreg, 'A'); W = (nt + 63) / 64; if (!W) W = 1;
  lin = xalloc((size_t)(N + 1) * W * 8); lout = xalloc((size_t)(N + 1) * W * 8); written = xalloc(W * 8);
  for (int ch = 1; ch;) { ch = 0; for (int i = N - 1; i >= 0; i--) { if (isext[i]) continue; u64 *li = lin + i * W, *lo = lout + i * W; uses(i, &def, us, &nu); if (def >= 0) written[def >> 6] |= 1ull << (def & 63);
      #define JOIN(t) { u64 *z_ = lin + (t) * W; for (int k = 0; k < W; k++) lo[k] |= z_[k]; }
      Ins *x = &I[i]; if (!(x->op == JMP || x->op == TSWITCH || x->op == LSWITCH || x->op == RET || x->op == RETV || x->op == THROW)) JOIN(NX(i)) SUCC(i, JOIN)
      for (int k = 0; k < W; k++) { u64 s = lo[k]; if (def >= 0) for (int q = 0; q < 4; q++) { int z = tid[tv[def].v * 4 + q]; if (z >= 0 && z >> 6 == k) s &= ~(1ull << (z & 63)); } s |= li[k]; if (s != li[k]) li[k] = s, ch = 1; }
      for (int k = 0; k < nu; k++) { u64 z = 1ull << (us[k] & 63); if (!(li[us[k] >> 6] & z)) li[us[k] >> 6] |= z, ch = 1; }
      if (m->nex) { Ins *or = org[i]; int c = ctx[i]; for (; c; or = cx[c].at, c = cx[c].up); int bc = m->bpc[or - m->ins], ex = tid[m->excreg * 4]; for (int h = 0; h < m->nex; h++) if (bc >= m->ex[h].s && bc < m->ex[h].e) { u64 *z = lin + map0[m->ht[h]] * W; for (int k = 0; k < W; k++) { u64 s = z[k]; if (ex >= 0 && ex >> 6 == k) s &= ~(1ull << (ex & 63)); if (s & ~li[k]) li[k] |= s, ch = 1; } } } } }
  if (m->nex) { int e = id(m->excreg, 'A'); written[e >> 6] |= 1ull << (e & 63); }
  // variables locales, groupées par type
  tl = malloc((nt + 1) * sizeof(int)); int cnt[4] = {0}, base = L_FIX; for (int q = 0; q < 4; q++) { for (int k = 0; k < nt; k++) if (ti(tv[k].t) == q) { tl[k] = base + cnt[q]++; } base += cnt[q]; }
  // module
  wn = 0; static const u8 head[] = { 0, 'a', 's', 'm', 1, 0, 0, 0, 1, 11, 2, 0x60, 2, 0x7F, 0x7F, 1, 0x7F, 0x60, 0, 1, 0x7F, 2, 34, 5, 1, 'e', 1, 'm', 2, 0, 1, 1, 'e', 1, 't', 1, 0x70, 0, 0, 1, 'e', 1, 's', 0, 0, 1, 'e', 1, 'i', 0, 0, 1, 'e', 1, 'k', 0, 1, 3, 2, 1, 0, 7, 5, 1, 1, 'f', 0, 3 };
  for (u32 k = 0; k < sizeof head; k++) b(head[k]); int code = wn;
  ul(5); ul(4); b(0x7F); ul(1); b(0x7E); static const u8 VT[] = { 0x7F, 0x7E, 0x7D, 0x7C }; w[code]++; ul(cnt[0]); b(VT[0]); for (int q = 1; q < 4; q++) { ul(cnt[q]); b(VT[q]); } // groupes : 4 i32, 1 i64, I, J, F, D
  get(L_R); con(24); b(SUB); set(L_B); con(TICK); set(L_CNT); depth_ = sp = 0; int k = 0;
  #define OPENAT(p) for (; k < nsc && sc[k].s == (p); k++) { open_(sc[k].loop ? LOOP : BLOCK, 0x40); stk[sp++] = k; if (sp > 4000) goto done; }
  OPENAT(-1)
  if (ne) { get(L_E); open_(IF, 0x40); for (int e = 0; e < ne; e++) { get(L_E); con(e + 1); b(IEQ); open_(IF, 0x40); FORSET(q, lin + ent[e] * W) { get(L_B); mem(LDOP[ti(tv[q].t)], off(tv[q].v)); set(tl[q]); } jump(BR, -2, ent[e]); close_(); } close_(); }
  FORSET(q, lin) { get(L_B); mem(LDOP[ti(tv[q].t)], off(tv[q].v)); set(tl[q]); }
  for (int i = 0; i < N; i++) { if (isext[i]) continue; int lead = 0; while (sp && sc[stk[sp - 1]].e <= i) { close_(); sp--; lead = 1; } if (k < nsc && sc[k].s == i && sc[k].loop) lead = 1; int k0 = k; OPENAT(i) for (int q = k0; q < k; q++) lead |= sc[q].loop; if (lead) memset(nnv, 0, nv); if (!(m->flags & ACC_STATIC) && tid[0] >= 0 && !HAS(written, tid[0])) nnv[0] = 1;
    if (!seen[i]) continue; if (hdr[i]) { get(L_CNT); con(1); b(SUB); b(TEE); ul(L_CNT); b(EQZ); open_(IF, 0x40); b(CALL); ul(F_TICK); outif(i); con(TICK); set(L_CNT); close_(); }
    Ins *x = &I[i]; if (x->op == MOV || x->op == LDC || x->op == I2L || x->op == IADDI || x->op == ISUBI) { char t[3]; ty(i, t); if (!HAS(lout + i * W, id(x->a, t[0]))) continue; }
    emit1(i, NX(i)); }
  while (sp) { close_(); sp--; } b(0); b(END); if (bad || depth_) goto done;
  { int at = code, n = wn - code; u8 t[5]; int z = 0; u32 x = n; do { t[z++] = (x & 127) | (x > 127 ? 128 : 0); } while (x >>= 7); for (int i = 0; i <= z; i++) b(0); memmove(w + at + z + 1, w + at, n); w[at] = 1; memcpy(w + at + 1, t, z); sect(10, code); }
  { int f = js_jit(w, wn); if (f && vm.trace) fprintf(stderr, "[jit] %s.%s%s\n", m->cls->name, m->name, m->desc); if (f) { free(m->jmap); m->jmap = jm; jm[0] = 1; m->jcode = (u8 *)f; jm = 0; ok = 1; } }
done:
  free(tid); free(tl); free(isext); free(seen); free(hdr); free(nnv); free(jm); free(us); free(work); free(ent); free(lin); free(lout); free(written); if (ok) return 1;
fail:
  m->nojit = 1; m->jmap = 0; m->jcode = jstub_enter; if (vm.trace) fprintf(stderr, "[jit] refus %s.%s\n", m->cls->name, m->name); return 0;
}
#endif
