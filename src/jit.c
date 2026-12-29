// JIT x86-64. Vivacité + coloration de graphe, puis émission directe.
// Tout état vit dans le cadre Java : le code peut sortir vers l'interpréteur à n'importe quelle instruction.
// Une méthode intégrée (inlining) garde pour "maison" mémoire l'emplacement exact qu'aurait eu son cadre :
// une sortie au milieu d'un corps intégré n'a donc qu'à écrire les en-têtes des cadres manquants.
#include "jvm.h"
#ifndef JIT
int jit_init(void) { return 0; } int jit_compile(Method *m) { m->nojit = 1; return 0; }
#else
#include <sys/mman.h>
enum { AX, CX, DX, BX, SP, BP, SI, DI, R8, R9, R10, R11, R12, R13, R14, R15 };   // rbx = cadre, r14 = budget, r15 = &vm
static const u8 GP[] = { SI, DI, R8, R9, R10, R11, BP, R12, R13 };
static u8 *base, *p, *end, *epilogue, *xcommon;
#define VMO(f) ((i32)offsetof(VM, f))
#define CODESZ (32u << 20)
// ---- Encodeur
static void b1(int x) { *p++ = x; }
static void d4(i32 x) { memcpy(p, &x, 4); p += 4; }
static void q8(u64 x) { memcpy(p, &x, 8); p += 8; }
static void pre(int w, int pfx, int op, int r, int x, int b, int bytereg) { if (pfx) b1(pfx); int rex = w << 3 | (r >> 3) << 2 | (x >> 3) << 1 | b >> 3; if (rex || bytereg) b1(0x40 | rex); if (op > 0xFF) b1(0x0F); b1(op & 0xFF); }
static void rr(int w, int pfx, int op, int r, int m) { pre(w, pfx, op, r, 0, m, op == 0xFBE || op == 0xFB6 || op == 0x88 || (op >= 0xF90 && op <= 0xF9F)); b1(0xC0 | (r & 7) << 3 | (m & 7)); }
static void rm(int w, int pfx, int op, int r, int b, i32 d) { pre(w, pfx, op, r, 0, b, op == 0x88 && r > 3); int s = d == (i8)d; b1((s ? 0x40 : 0x80) | (r & 7) << 3 | (b & 7)); if ((b & 7) == 4) b1(0x24); if (s) b1(d); else d4(d); }
static void rx(int w, int pfx, int op, int r, int b, int x, int sc, i32 d) { pre(w, pfx, op, r, x, b, op == 0x88 && r > 3); b1(0x44 | (r & 7) << 3); b1(sc << 6 | (x & 7) << 3 | (b & 7)); b1(d); }
static void movi(int r, u64 v) { if (!v) rr(0, 0, 0x31, r, r); else if (v == (u32)v) { if (r > 7) b1(0x41); b1(0xB8 | (r & 7)); d4(v); } else if ((i64)v == (i32)v) { rr(1, 0, 0xC7, 0, r); d4(v); } else { b1(0x48 | r >> 3); b1(0xB8 | (r & 7)); q8(v); } }
static void alui(int w, int n, int r, i32 v) { if (v == (i8)v) { rr(w, 0, 0x83, n, r); b1(v); } else { rr(w, 0, 0x81, n, r); d4(v); } }
static u8 *jcc8(int c) { b1(0x70 | c); b1(0); return p; } static u8 *jmp8(void) { b1(0xEB); b1(0); return p; }
static void here(u8 *j) { int d = p - j; if (d > 127) { fputs("mjvm: jit, saut court\n", stderr); abort(); } j[-1] = d; }
static u8 *jcc32(int c) { if (c < 0) b1(0xE9); else { b1(0x0F); b1(0x80 | c); } d4(0); return p; } static void here32(u8 *j) { i32 d = p - j; memcpy(j - 4, &d, 4); }

// ---- État de compilation
typedef unsigned __int128 S; enum { NC = 128 };                                   // ensemble de registres virtuels candidats
static inline int sctz(S s) { return (u64)s ? __builtin_ctzll((u64)s) : 64 + __builtin_ctzll((u64)(s >> 64)); }
typedef struct { Method *m; int base, vb, up; Ins *at; } Ctx; static Ctx cx[256]; static int ncx; // méthode intégrée, son cadre, l'appelant et l'appel
static Method *M; static Ins *I, **org; static u8 *ctx, rfp[4096]; static u16 home[4096]; static int nv; // home : case mémoire d'un registre virtuel ; des corps voisins partagent la même
static int N, cap, nc, cidx[4096], cv[NC], *map0; static i8 rg[NC]; static S *lin, *lout, written, nn, alwaysnn; static u8 **lab, *hdr, *lead, *isext;
typedef struct { u8 *at; int to, kind; } Fix; static Fix *fx; static int nfx, cfx; // kind 0 : cible ; 1 : sortie avec sauvegarde ; 2 : sortie nue ; 3 : table absolue
static void fix(u8 *at, int to, int kind) { if (nfx == cfx) fx = realloc(fx, (cfx = cfx ? cfx * 2 : 256) * sizeof *fx); fx[nfx++] = (Fix){ at, to, kind }; }
static void jto(int c, int t) { fix(jcc32(c), t, 0); }
static void jexit(int c, int i) { fix(jcc32(c), i, 1); }
#define FP(v) (rfp[v])
#define BIT(v) (cidx[v] >= 0 ? (S)1 << cidx[v] : 0)
static int loc(int v) { return cidx[v] >= 0 ? rg[cidx[v]] : -1; }
static int ud(Ins *i, int *def, u16 *u) { const char *f = opfmt[i->op]; int n = 0; *def = -1; if (f[0] == 'd' && i->a != NOREG) *def = i->a; if (f[0] == 'u') u[n++] = i->a; if (f[1] == 'u') u[n++] = i->b; if (f[2] == 'u') u[n++] = i->c;
  if (HASARGS(i->op)) { u16 *a = (u16 *)(i + 1); for (int k = 0; k < i->b; k++) u[n++] = a[k]; } if ((i->op == SYNCIN || i->op == SYNCOUT) && !(M->flags & ACC_STATIC)) u[n++] = 0; return n; }
static void rv(int w, int pfx, int op, int r, int v) { int l = loc(v); if (l >= 0) rr(w, pfx, op, r, l); else rm(w, pfx, op, r, BX, home[v] * 8); }  // op r, v
static void ld(int w, int r, int v) { if (loc(v) != r) rv(w, 0, 0x8B, r, v); }
static int in(int w, int v, int s) { int l = loc(v); if (l >= 0) return l; ld(w, s, v); return s; }
static int dst(int v, int s) { int l = loc(v); return l >= 0 ? l : s; }
static void st(int v, int r) { int l = loc(v); if (l < 0) rm(1, 0, 0x89, r, BX, home[v] * 8); else if (l != r) rr(1, 0, 0x8B, l, r); }
static void fld_(int x, int v) { int l = loc(v); if (l < 0) rm(0, 0xF2, 0xF10, x, BX, home[v] * 8); else if (l != x) rr(0, 0, 0xF28, x, l); }
static int fin(int v, int s) { int l = loc(v); if (l >= 0) return l; fld_(s, v); return s; }
static void fst(int v, int x) { int l = loc(v); if (l < 0) rm(0, 0xF2, 0xF11, x, BX, home[v] * 8); else if (l != x) rr(0, 0, 0xF28, l, x); }
static void spill(S s) { for (s &= written; s; s &= s - 1) { int c = sctz(s), v = cv[c]; if (rg[c] < 0) continue; if (FP(v)) rm(0, 0xF2, 0xF11, rg[c], BX, home[v] * 8); else rm(1, 0, 0x89, rg[c], BX, home[v] * 8); } }
static void reload(S s) { for (; s; s &= s - 1) { int c = sctz(s), v = cv[c]; if (rg[c] < 0) continue; if (FP(v)) rm(0, 0xF2, 0xF10, rg[c], BX, home[v] * 8); else rm(1, 0, 0x8B, rg[c], BX, home[v] * 8); } }
static S handlers(int i) { S s = 0; Ins *o = org[i]; for (int c = ctx[i];; o = cx[c].at, c = cx[c].up) if (!c) { int b = M->bpc[o - M->ins]; for (int h = 0; h < M->nex; h++) if (b >= M->ex[h].s && b < M->ex[h].e) s |= lin[map0[M->ht[h]]] & ~BIT(M->excreg); return s; } }

int jslow(Val *R, Ins *pc) { switch (pc->op) { case NEW: case NEWARR: case CONCAT: case MKLAM: case MULTI: if (vm.gcbytes > vm.gclimit) return 1; }
  FPC(R) = pc; vm.R = R; if (slowop(R, pc)) { vm.exc = 0; return 1; } return 0; }
static int jmiss(Val *R, Ins *pc) { vm.ret.p = icfind(pc->p, R[*(u16 *)(pc + 1)].a->cls); return !vm.ret.p; }
static int jnative(Val *nR) { Method *m = FM(nR); vm.R = FPREV(nR); vm.ret = m->fn(nR); return vm.exc || vm.resched; }
static void ccall(void *f) { rm(1, 0, 0x89, SP, R15, VMO(jsp)); alui(1, 4, SP, -16); movi(AX, (u64)f); rr(0, 0, 0xFF, 2, AX); rm(1, 0, 0x8B, SP, R15, VMO(jsp)); rr(0, 0, 0x85, AX, AX); }
static void stimm(int b, i32 d, void *v) { u64 x = (u64)v; if ((i64)x == (i32)x) { rm(1, 0, 0xC7, 0, b, d); d4(x); } else { movi(CX, x); rm(1, 0, 0x89, CX, b, d); } }
static void frames(int c) { if (!c) return; int u = cx[c].up, b = cx[c].base * 8; frames(u); stimm(BX, cx[u].base * 8 - 16, cx[c].at); stimm(BX, b - 24, cx[c].m); rm(1, 0, 0x8D, CX, BX, cx[u].base * 8); rm(1, 0, 0x89, CX, BX, b - 8); } // en-têtes des cadres intégrés
#define RBASE(i) (cx[ctx[i]].base * 8)
static void hcall(void *f, int i) { spill(lin[i]); frames(ctx[i]); rm(1, 0, 0x8D, DI, BX, RBASE(i)); movi(SI, (u64)org[i]); ccall(f); fix(jcc32(5), i, 2); reload(lout[i]); } // repli en C
static void chk(int v, int r, int i) { if ((nn | alwaysnn) & BIT(v)) return; rr(1, 0, 0x85, r, r); jexit(4, i); nn |= BIT(v); }
static void alu(int w, int op, Ins *i, int comm) { int b = i->b, c = i->c, d = dst(i->a, AX); if (loc(c) == d && loc(b) != d) { if (comm) { int t = b; b = c; c = t; } else d = AX; }
  if (op == 0x03 && loc(b) >= 0 && loc(c) >= 0 && loc(b) != d) { rx(w, 0, 0x8D, d, loc(b), loc(c), 0, 0); st(i->a, d); return; }
  ld(w, d, b); rv(w, 0, op, d, c); st(i->a, d); }
static void alim(int w, int n, Ins *i, i32 v) { int d = dst(i->a, AX), b = loc(i->b); if (n == 0 && b >= 0 && b != d) rm(w, 0, 0x8D, d, b, v); else { ld(w, d, i->b); if (v == 1 && n == 0) rr(w, 0, 0xFF, 0, d); else alui(w, n, d, v); } st(i->a, d); }
static void shft(int w, int n, Ins *i, int imm) { int d = dst(i->a, AX); if (imm) { ld(w, d, i->b); rr(w, 0, 0xC1, n, d); b1(i->i & (w ? 63 : 31)); } else { ld(0, CX, i->c); ld(w, d, i->b); rr(w, 0, 0xD3, n, d); } st(i->a, d); }
static void divi(int w, int rem, Ins *i, int idx, int imm) {
  if (imm && !w && i->i >= 2) { // division par constante : multiplication 64 bits
    int L = 32 - __builtin_clz(i->i - 1); u64 m = ((u64)1 << (31 + L)) / i->i + 1; rv(1, 0, 0x63, AX, i->b); movi(CX, m); rr(1, 0, 0xFAF, AX, CX); rr(1, 0, 0xC1, 7, AX); b1(31 + L); ld(0, CX, i->b); rr(0, 0, 0xC1, 5, CX); b1(31); rr(0, 0, 0x03, AX, CX);
    if (rem) { rr(0, 0, 0x69, AX, AX); d4(i->i); ld(0, CX, i->b); rr(0, 0, 0x2B, CX, AX); st(i->a, CX); } else st(i->a, AX); return; }
  if (imm) movi(CX, (u64)(i64)i->i); else { ld(w, CX, i->c); rr(w, 0, 0x85, CX, CX); jexit(4, idx); }
  ld(w, AX, i->b); alui(w, 7, CX, -1); u8 *n = jcc8(4); if (w) b1(0x48); b1(0x99); rr(w, 0, 0xF7, 7, CX); u8 *e = jmp8(); here(n); if (rem) rr(0, 0, 0x31, DX, DX); else rr(w, 0, 0xF7, 3, AX); here(e); st(i->a, rem ? DX : AX); }
static void fop(int pf, int op, Ins *i, int comm) { int b = i->b, c = i->c, d = dst(i->a, 0); if (loc(c) == d && loc(b) != d) { if (comm) { int t = b; b = c; c = t; } else d = 0; } fld_(d, b); rv(0, pf, op, d, c); fst(i->a, d); }
static void fjmp(int pf, int k, Ins *i, int t) { int a = i->a, b = i->b; if (k < 4) { int x = a; a = b; b = x; } rv(0, pf, 0xF2E, fin(a, 0), b); // k : < !< <= !<= == !=
  if (k == 4) { u8 *n = jcc8(10); jto(4, t); here(n); } else if (k == 5) { jto(10, t); jto(5, t); } else { static const u8 cc[] = { 7, 6, 3, 2 }; jto(cc[k], t); } }
static void f2i(int w, int pf, Ins *i, int idx) { rv(w, pf, 0xF2C, AX, i->b); if (w) { movi(CX, 1ull << 63); rr(1, 0, 0x3B, AX, CX); } else alui(0, 7, AX, 1 << 31); u8 *ok = jcc32(5); hcall(jslow, idx); u8 *e = jcc32(-1); here32(ok); st(i->a, AX); here32(e); }
static int elt(Ins *i, int idx) { int a = in(1, i->b, DX); chk(i->b, a, idx); int x = in(0, i->c, CX); rm(0, 0, 0x3B, x, a, offsetof(Obj, len)); jexit(3, idx); return a; }
static const struct { u8 w, pf; u16 l, s; u8 sc; } TY[] = { {0,0,0xFBE,0x88,0},{0,0,0xFB7,0x89,1},{0,0,0xFBF,0x89,1},{0,0,0x8B,0x89,2},{1,0,0x8B,0x89,3},{0,0xF3,0xF10,0xF11,2},{0,0xF2,0xF10,0xF11,3},{1,0,0x8B,0x89,3} };
#define SPF(t) ((t) == 1 || (t) == 2 ? 0x66 : TY[t].pf)
#define ISF(t) ((t) == 5 || (t) == 6)
static void bsw(int r, Switch *s, int lo, int hi, int i) { if (lo > hi) { jto(-1, i + s->def); return; } int m = (lo + hi) >> 1; alui(0, 7, r, s->t[2 * m]); jto(4, i + s->t[2 * m + 1]); if (lo == hi) { jto(-1, i + s->def); return; } u8 *g = jcc32(15); bsw(r, s, lo, m - 1, i); here32(g); bsw(r, s, m + 1, hi, i); }

static void call(Ins *i, int idx) {
  int rb = RBASE(idx), off = rb + (cx[ctx[idx]].m->nregs + FHS) * 8; u16 *a = (u16 *)(i + 1); S live = lout[idx] & ~(i->a != NOREG ? BIT(i->a) : 0);
  if (i->op != INVS) chk(a[0], in(1, a[0], AX), idx);
  rm(1, 0, 0x8D, DX, BX, off); rm(1, 0, 0x3B, DX, R15, VMO(limit)); jexit(7, idx);
  frames(ctx[idx]); spill(i->op == INVI ? lin[idx] : live | handlers(idx));
  for (int k = 0; k < i->b; k++) { int v = a[k], l = loc(v); if (l >= 0 && FP(v)) rm(0, 0xF2, 0xF11, l, BX, off + k * 8); else { if (l < 0) ld(1, l = CX, v); rm(1, 0, 0x89, l, BX, off + k * 8); } }
  if (i->op == INVV) { int o = in(1, a[0], AX); rm(1, 0, 0x8B, AX, o, 0); rm(1, 0, 0x8B, AX, AX, offsetof(Class, vt)); rm(1, 0, 0x8B, AX, AX, i->m->vidx * 8); }
  else if (i->op == INVI) { int o = in(1, a[0], AX); rm(1, 0, 0x8B, CX, o, 0); movi(DX, (u64)i->p); u8 *ok[4], *e; int ne = ((ICall *)i->p)->n; ne = ne < 1 ? 1 : ne > 4 ? 4 : ne;
    for (int k = 0; k < ne; k++) { rm(1, 0, 0x8B, AX, DX, offsetof(ICall, e) + 16 * k + 8); rm(1, 0, 0x3B, CX, DX, offsetof(ICall, e) + 16 * k); ok[k] = jcc8(4); }
    rm(1, 0, 0x8D, DI, BX, rb); movi(SI, (u64)org[idx]); ccall(jmiss); fix(jcc32(5), idx, 2); rm(1, 0, 0x8B, AX, R15, VMO(ret)); for (int k = 0; k < ne; k++) here(ok[k]); (void)e; }
  else movi(AX, (u64)i->m);
  stimm(BX, rb - 16, org[idx]); if (rb) { rm(1, 0, 0x8D, CX, BX, rb); rm(1, 0, 0x89, CX, BX, off - 8); } else rm(1, 0, 0x89, BX, BX, off - 8); rm(1, 0, 0x89, AX, BX, off - 24); alui(1, 0, BX, off); rm(0, 0, 0xFF, 2, AX, 0); if (rb) alui(1, 5, BX, rb);
  reload(live); if (i->a != NOREG && lout[idx] & BIT(i->a) || (i->a != NOREG && !BIT(i->a))) { if (FP(i->a) && loc(i->a) >= 0) rr(1, 0x66, 0xF6E, loc(i->a), AX); else st(i->a, AX); } }

static void emit1(Ins *i, int idx) {
  int o = i->op, t = idx + i->t, d; 
  switch (o) {
  case NOP: break;
  case MOV: if (FP(i->a)) { if (loc(i->a) >= 0) fld_(loc(i->a), i->b); else fst(i->a, fin(i->b, 0)); } else { int r = in(1, i->b, dst(i->a, AX)); st(i->a, r); } if (nn & BIT(i->b)) { nn |= BIT(i->a); return; } break;
  case LDC: if (FP(i->a) && (d = loc(i->a)) >= 0) { if (!i->u) rr(0, 0, 0xF57, d, d); else { movi(AX, i->u); rr(1, 0x66, 0xF6E, d, AX); } } else { d = dst(i->a, AX); movi(d, i->u); st(i->a, d); } break;
  case IADD: alu(0, 0x03, i, 1); break; case LADD: alu(1, 0x03, i, 1); break; case ISUB: alu(0, 0x2B, i, 0); break; case LSUB: alu(1, 0x2B, i, 0); break; case IMUL: alu(0, 0xFAF, i, 1); break; case LMUL: alu(1, 0xFAF, i, 1); break;
  case IAND: alu(0, 0x23, i, 1); break; case LAND: alu(1, 0x23, i, 1); break; case IOR: alu(0, 0x0B, i, 1); break; case LOR: alu(1, 0x0B, i, 1); break; case IXOR: alu(0, 0x33, i, 1); break; case LXOR: alu(1, 0x33, i, 1); break;
  case IADDI: alim(0, 0, i, i->i); break; case LADDI: alim(1, 0, i, i->i); break; case ISUBI: alim(0, 5, i, i->i); break; case LSUBI: alim(1, 5, i, i->i); break; case IANDI: alim(0, 4, i, i->i); break; case LANDI: alim(1, 4, i, i->i); break; case IORI: alim(0, 1, i, i->i); break; case LORI: alim(1, 1, i, i->i); break; case IXORI: alim(0, 6, i, i->i); break; case LXORI: alim(1, 6, i, i->i); break;
  case IMULI: case LMULI: d = dst(i->a, AX); if (i->i > 0 && !(i->i & (i->i - 1))) { ld(o == LMULI, d, i->b); rr(o == LMULI, 0, 0xC1, 4, d); b1(__builtin_ctz(i->i)); } else { rv(o == LMULI, 0, 0x69, d, i->b); d4(i->i); } st(i->a, d); break;
  case ISHL: shft(0, 4, i, 0); break; case ISHR: shft(0, 7, i, 0); break; case IUSHR: shft(0, 5, i, 0); break; case LSHL: shft(1, 4, i, 0); break; case LSHR: shft(1, 7, i, 0); break; case LUSHR: shft(1, 5, i, 0); break;
  case ISHLI: shft(0, 4, i, 1); break; case ISHRI: shft(0, 7, i, 1); break; case IUSHRI: shft(0, 5, i, 1); break; case LSHLI: shft(1, 4, i, 1); break; case LSHRI: shft(1, 7, i, 1); break; case LUSHRI: shft(1, 5, i, 1); break;
  case IDIV: divi(0, 0, i, idx, 0); break; case IREM: divi(0, 1, i, idx, 0); break; case LDIV: divi(1, 0, i, idx, 0); break; case LREM: divi(1, 1, i, idx, 0); break; case IDIVI: divi(0, 0, i, idx, 1); break; case IREMI: divi(0, 1, i, idx, 1); break; case LDIVI: divi(1, 0, i, idx, 1); break; case LREMI: divi(1, 1, i, idx, 1); break;
  case FADD: fop(0xF3, 0xF58, i, 1); break; case FSUB: fop(0xF3, 0xF5C, i, 0); break; case FMUL: fop(0xF3, 0xF59, i, 1); break; case FDIV: fop(0xF3, 0xF5E, i, 0); break; case DADD: fop(0xF2, 0xF58, i, 1); break; case DSUB: fop(0xF2, 0xF5C, i, 0); break; case DMUL: fop(0xF2, 0xF59, i, 1); break; case DDIV: fop(0xF2, 0xF5E, i, 0); break;
  case DSQRT: d = dst(i->a, 0); rv(0, 0xF2, 0xF51, d, i->b); fst(i->a, d); break;
  case INEG: case LNEG: d = dst(i->a, AX); ld(o == LNEG, d, i->b); rr(o == LNEG, 0, 0xF7, 3, d); st(i->a, d); break;
  case FNEG: case DNEG: d = dst(i->a, 0); movi(AX, o == FNEG ? 1ull << 31 : 1ull << 63); rr(1, 0x66, 0xF6E, 1, AX); fld_(d, i->b); rr(0, 0, 0xF57, d, 1); fst(i->a, d); break;
  case I2L: d = dst(i->a, AX); rv(1, 0, 0x63, d, i->b); st(i->a, d); break; case L2I: d = dst(i->a, AX); rv(0, 0, 0x8B, d, i->b); st(i->a, d); break;
  case I2B: d = dst(i->a, AX); rv(0, 0, 0xFBE, d, i->b); st(i->a, d); break; case I2C: d = dst(i->a, AX); rv(0, 0, 0xFB7, d, i->b); st(i->a, d); break; case I2S: d = dst(i->a, AX); rv(0, 0, 0xFBF, d, i->b); st(i->a, d); break;
  case I2F: case I2D: case L2F: case L2D: d = dst(i->a, 0); rr(0, 0, 0xF57, d, d); rv(o == L2F || o == L2D, o == I2F || o == L2F ? 0xF3 : 0xF2, 0xF2A, d, i->b); fst(i->a, d); break;
  case F2D: case D2F: d = dst(i->a, 0); rv(0, o == F2D ? 0xF3 : 0xF2, 0xF5A, d, i->b); fst(i->a, d); break;
  case F2I: f2i(0, 0xF3, i, idx); break; case D2I: f2i(0, 0xF2, i, idx); break; case F2L: f2i(1, 0xF3, i, idx); break; case D2L: f2i(1, 0xF2, i, idx); break;
  case LCMP: { int a = in(1, i->b, AX); rv(1, 0, 0x3B, a, i->c); rr(0, 0, 0xF9F, 0, AX); rr(0, 0, 0xF9C, 0, CX); rr(0, 0, 0xFB6, AX, AX); rr(0, 0, 0xFB6, CX, CX); rr(0, 0, 0x2B, AX, CX); st(i->a, AX); break; }
  case IJEQ ... IJLE: case LJEQ ... LJLE: { static const u8 cc[] = { 4, 5, 12, 13, 15, 14 }; int w = o >= LJEQ; rv(w, 0, 0x3B, in(w, i->a, AX), i->b); jto(cc[o - (w ? LJEQ : IJEQ)], t); break; }
  case IJEQI ... IJLEI: case LJEQI ... LJLEI: { static const u8 cc[] = { 4, 5, 12, 13, 15, 14 }; int w = o >= LJEQI, r = in(w, i->a, AX); if (i->i) alui(w, 7, r, i->i); else rr(w, 0, 0x85, r, r); jto(cc[o - (w ? LJEQI : IJEQI)], t); break; }
  case FJLT ... FJNE: fjmp(0, o - FJLT, i, t); break; case DJLT ... DJNE: fjmp(0x66, o - DJLT, i, t); break;
  case AJEQ: case AJNE: rv(1, 0, 0x3B, in(1, i->a, AX), i->b); jto(o == AJEQ ? 4 : 5, t); break;
  case AJNULL: case AJNNULL: d = in(1, i->a, AX); rr(1, 0, 0x85, d, d); jto(o == AJNULL ? 4 : 5, t); if (o == AJNULL) nn |= BIT(i->a); break;
  case JMP: if (t != idx + 1) jto(-1, t); break;
  case LSWITCH: { Switch *s = i->p; d = in(0, i->a, AX); bsw(d, s, 0, (int)s->n - 1, idx); break; }
  case TSWITCH: { Switch *s = i->p; ld(0, CX, i->a); if (s->lo) alui(0, 5, CX, s->lo); alui(0, 7, CX, s->n); jto(3, idx + s->def); u8 *q = p + 10 + 4 + 0; (void)q; b1(0x48); b1(0xB8); u8 *im = p; q8(0); rx(0, 0, 0xFF, 4, AX, CX, 3, 0); while ((u64)p & 7) b1(0xCC); u64 tb = (u64)p; memcpy(im, &tb, 8); for (u32 k = 0; k < s->n; k++) { q8(0); fix(p, idx + s->t[k], 3); } break; }
  case ARRLEN: { int a = in(1, i->b, DX); chk(i->b, a, idx); d = dst(i->a, AX); rm(0, 0, 0x8B, d, a, offsetof(Obj, len)); st(i->a, d); break; }
  case ALD_B ... ALD_A: { int k = o - ALD_B, a = elt(i, idx); ld(0, CX, i->c); d = dst(i->a, ISF(k) ? 0 : AX); rx(TY[k].w, TY[k].pf, TY[k].l, d, a, CX, TY[k].sc, DATA); if (ISF(k)) fst(i->a, d); else st(i->a, d); break; }
  case AST_B ... AST_D: { int k = o - AST_B, a = elt(i, idx); ld(0, CX, i->c); d = ISF(k) ? fin(i->a, 0) : in(1, i->a, AX); rx(TY[k].w, SPF(k), TY[k].s, d, a, CX, TY[k].sc, DATA); break; }
  case AST_A: { int a = elt(i, idx), v = in(1, i->a, AX); u8 *s = 0, *z, *e = 0, *ob; rr(1, 0, 0x85, v, v); z = jcc8(4); rm(1, 0, 0x8B, CX, a, 0); rm(1, 0, 0x8B, CX, CX, offsetof(Class, elem)); rm(1, 0, 0x3B, CX, v, 0); e = jcc8(4); alui(1, 7, CX, (i32)(i64)vm.Object); ob = jcc8(4); s = jcc32(-1); here(z); here(e); if ((i64)vm.Object == (i32)(i64)vm.Object) here(ob); else ob[-1] = s - 5 - ob;
    ld(0, CX, i->c); rx(1, 0, 0x89, v, a, CX, 3, DATA); u8 *done = jcc32(-1); here32(s); hcall(jslow, idx); here32(done); break; }
  case GETF_B ... GETF_A: { int k = o - GETF_B, a = in(1, i->b, DX); chk(i->b, a, idx); d = dst(i->a, ISF(k) ? 0 : AX); rm(TY[k].w, TY[k].pf, TY[k].l, d, a, i->i); if (ISF(k)) fst(i->a, d); else st(i->a, d); break; }
  case PUTF_B ... PUTF_A: { int k = o - PUTF_B, a = in(1, i->b, DX); chk(i->b, a, idx); d = ISF(k) ? fin(i->a, 0) : in(1, i->a, AX); rm(TY[k].w, SPF(k), TY[k].s, d, a, i->i); break; }
  case GETS: movi(DX, i->u); if (FP(i->a)) { d = dst(i->a, 0); rm(0, 0xF2, 0xF10, d, DX, 0); fst(i->a, d); } else { d = dst(i->a, AX); rm(1, 0, 0x8B, d, DX, 0); st(i->a, d); } break;
  case PUTS: movi(DX, i->u); if (FP(i->a)) rm(0, 0xF2, 0xF11, fin(i->a, 0), DX, 0); else rm(1, 0, 0x89, in(1, i->a, AX), DX, 0); break;
  case NEW: { extern int sizeclass(u32, u32 *); u32 z; if (i->k->isize > 32768) { hcall(jslow, idx); nn |= BIT(i->a); return; } int c = sizeclass(i->k->isize, &z), ro = VMO(run) + c * (int)sizeof(Run); // allocation "bump" en ligne
    rm(1, 0, 0x8B, AX, R15, ro); rm(1, 0, 0x8D, CX, AX, z); rm(1, 0, 0x3B, CX, R15, ro + 8); u8 *s = jcc32(7); rm(1, 0, 0x89, CX, R15, ro); stimm(AX, 0, i->k); rm(0, 0, 0x8B, CX, R15, VMO(epoch)); rm(0, 0, 0x89, CX, AX, 8); st(i->a, AX); u8 *e = jcc32(-1); here32(s); hcall(jslow, idx); here32(e); nn |= BIT(i->a); return; }
  case INST: case CAST: { Class *k = i->k; int v = o == INST ? i->b : i->a, a = in(1, v, DX); int simple = !(k->flags & ACC_INTERFACE) && !k->elem && k->depth < 8;
    if (o == CAST) { rr(1, 0, 0x85, a, a); u8 *z = jcc32(4); rm(1, 0, 0x8B, CX, a, 0); movi(AX, (u64)k); rr(1, 0, 0x3B, CX, AX); u8 *e = jcc32(4), *f = 0; if (simple) { rm(1, 0, 0x3B, AX, CX, offsetof(Class, supers) + 8 * k->depth); f = jcc32(4); } hcall(jslow, idx); here32(z); here32(e); if (f) here32(f); }
    else if (simple) { rr(1, 0, 0x85, a, a); u8 *z = jcc8(4); rm(1, 0, 0x8B, CX, a, 0); movi(AX, (u64)k); rm(1, 0, 0x3B, AX, CX, offsetof(Class, supers) + 8 * k->depth); rr(0, 0, 0xF94, 0, AX); rr(0, 0, 0xFB6, AX, AX); u8 *e = jmp8(); here(z); rr(0, 0, 0x31, AX, AX); here(e); st(i->a, AX); } else hcall(jslow, idx); break; }
  case GCHK: chk(i->a, in(1, i->a, AX), idx); break;
  case GUARD: { int a = in(1, i->a, DX); chk(i->a, a, idx); movi(AX, i->u); rm(1, 0, 0x3B, AX, a, 0); jto(5, idx + i->b); break; }
  case GUARDV: { int a = in(1, i->a, DX); chk(i->a, a, idx); rm(1, 0, 0x8B, CX, a, 0); rm(1, 0, 0x8B, CX, CX, offsetof(Class, vt)); movi(AX, i->u); rm(1, 0, 0x3B, AX, CX, i->m->vidx * 8); jto(5, idx + i->b); break; }
  case INVS: case INVSP: case INVV: case INVI: call(i, idx); break;
  case RETV: if (FP(i->a) && loc(i->a) >= 0) rr(1, 0x66, 0xF7E, loc(i->a), AX); else ld(1, AX, i->a); /* fallthrough */
  case RET: rm(1, 0, 0x8B, BX, BX, -8); b1(0xC3); break;
  case FREM: case DREM: case FCMPL: case FCMPG: case DCMPL: case DCMPG: case NEWARR: case CONCAT: case MKLAM: case MONIN: case MONOUT: case SYNCIN: case SYNCOUT: case TYPESW: hcall(jslow, idx); break;
  case RCAST: d = in(1, i->a, AX); rr(1, 0, 0x85, d, d); jexit(5, idx); break; // null passe toujours
  default: jexit(-1, idx); break;          // non résolu ou rare : l'interpréteur s'en charge
  }
  if (opfmt[o][0] == 'd' && i->a != NOREG) nn &= ~BIT(i->a);
}

void *jit_addr(Method *m, u32 off) { (void)m; return base + off; }
int jit_enter(void *code, Val *R) { return ((int (*)(void *, Val *, VM *))base)(code, R, &vm); }

// ---- Intégration des petites méthodes : I[] = copie du code avec registres décalés
static int node(Ins x, Ins *o, int c) { if (N == cap) { cap = cap ? cap * 2 : 512; I = realloc(I, cap * sizeof *I); org = realloc(org, cap * sizeof *org); ctx = realloc(ctx, cap); } I[N] = x; org[N] = o; ctx[N] = c; return N++; }
static int budget_;
static Method *candidate(Ins *x, int c, int e) {            // cible à intégrer, ou NULL
  Method *t = 0; if (x->op == INVS || x->op == INVSP) t = x->m; else if (x->op == INVI) { ICall *ic = x->p; if (ic->n <= 3) t = ic->e[e].m; } else if (x->op == INVV && !x->m->over && !(x->m->flags & ACC_ABSTRACT)) t = x->m;
  if (!t || !t->ins || t->nex || t->hot < 30 || t->isclinit || (t->flags & ACC_SYNC)) return 0;
  int d = 0, rec = 0; for (int k = c; ; k = cx[k].up) { rec += cx[k].m == t; if (!k) break; d++; }
  int z = t->nins; if (z > (d == 0 ? 60 : 36) || d > 7 || rec > 2 || (rec && z > 24) || z > budget_ || ncx > 250 || cx[c].base + cx[c].m->nregs + FHS + t->nregs > 900 || nv + t->nregs > 4000) return 0;
  budget_ -= z; return t; }
static void vregs(int k) { Ctx *q = &cx[k]; for (int v = 0; v < q->m->nregs; v++) { rfp[nv] = q->m->rfp[v]; home[nv++] = q->base + v; } }
static void expand(int c, int dst) {
  Method *m = cx[c].m; int b = cx[c].vb, n = m->nins; int *mp = malloc((n + 1) * sizeof(int)); int s0 = N, *fix_ = malloc((n + 1) * 3 * sizeof(int)), nf = 0; 
  for (int i = 0; i < n; i++) { Ins x = m->ins[i], *o = &m->ins[i]; mp[i] = N; const char *f = opfmt[x.op]; if (f[0] != '-' && x.a != NOREG) x.a += b; if (f[1] != '-') x.b += b; if (f[2] != '-') x.c += b;
    if (HASARGS(x.op)) { u16 *a = (u16 *)(o + 1); Method *t = candidate(&x, c, 0);
      if (t) { int g = -1, js[4], nj = 0;            // interface : jusqu'à 3 corps, chacun derrière sa garde
        for (int e = 0; t; t = x.op == INVI && ++e < 3 ? candidate(&x, c, e) : 0) {
          if (g >= 0) { I[g].b = N - g; g = -1; }
          if (x.op == INVSP) node((Ins){ GCHK, a[0] + b }, o, c); else if (x.op != INVS) { Ins q = { x.op == INVI ? GUARD : GUARDV, a[0] + b }; q.p = x.op == INVI ? (void *)((ICall *)x.p)->e[e].k : (void *)x.m; g = node(q, o, c); }
          int k = ncx++; cx[k] = (Ctx){ t, cx[c].base + m->nregs + FHS, nv, c, o }; vregs(k);
          const char *p = t->desc + 1; char ty; int s = 0; if (!(t->flags & ACC_STATIC)) { node((Ins){ MOV, cx[k].vb, a[0] + b }, o, c); s = 1; } while (*p != ')') { p = dtype(p, &ty); node((Ins){ MOV, cx[k].vb + s, a[s] + b }, o, c); s += ty == 'J' || ty == 'D' ? 2 : 1; }
          expand(k, x.a); if (g >= 0) js[nj++] = node((Ins){ JMP }, o, c); }
        if (g >= 0) { I[g].b = N - g; node(x, o, c); for (int e = 1; e <= x.c; e++) { Ins y = o[e]; u16 *r = (u16 *)&y; for (int q = 0; q < 8 && (e - 1) * 8 + q < x.b; q++) r[q] += b; node(y, o + e, c); } while (nj--) I[js[nj]].t = N - js[nj]; }
        for (int e = 1; e <= x.c; e++) mp[i + e] = N; i += x.c; continue; }
      node(x, o, c); for (int e = 1; e <= x.c; e++) { mp[i + e] = N; Ins y = o[e]; u16 *r = (u16 *)&y; for (int q = 0; q < 8 && (e - 1) * 8 + q < x.b; q++) r[q] += b; node(y, o + e, c); } i += x.c; continue; }
    if (c && (x.op == RET || x.op == RETV)) { if (x.op == RETV && dst != NOREG) node((Ins){ MOV, dst, x.a }, o, c); fix_[nf++] = node((Ins){ JMP }, o, c); continue; }
    if (x.op == TSWITCH || x.op == LSWITCH) { Switch *s = x.p; int z = sizeof *s + 4 * s->n * (1 + (x.op == LSWITCH)); Switch *q = xalloc(z); memcpy(q, s, z); x.p = q; x.b = i & 0xFFFF; x.c = i >> 16; }
    node(x, o, c); }
  mp[n] = N; for (int k = 0; k < nf; k++) I[fix_[k]].t = N - fix_[k];
  for (int j = s0; j < N; j++) { if (ctx[j] != c) continue; Ins *x = &I[j]; int i = org[j] - m->ins; if (HASARGS(x->op)) { j += x->c; continue; } if (org[j]->op != x->op) continue;
    if (x->op >= IJEQ && x->op <= JMP) x->t = mp[i + org[j]->t] - j; else if (x->op == TSWITCH || x->op == LSWITCH) { Switch *s = x->p; s->def = mp[i + s->def] - j; for (u32 k = 0; k < s->n; k++) { i32 *t = &s->t[x->op == TSWITCH ? k : 2 * k + 1]; *t = mp[i + *t] - j; } } }
  free(fix_); if (c) free(mp); else map0 = mp; }

int jit_compile(Method *m) {
  M = m; m->exits = 0; N = 0; if (m->jmap) { m->hot = 401; if (m->gen < 16) m->gen++; } // attente doublée à chaque recompilation
  if (!m->nojit && !m->isclinit && m->nins <= 6000 && m->nregs <= 900) { cx[0] = (Ctx){ m }; nv = 0; vregs(0); ncx = 1; budget_ = 700; free(map0); map0 = 0; expand(0, NOREG); }
  if (!N || end - p < N * 260 + 65536) { m->nojit = 1; m->jmap = 0; m->jcode = jstub_enter; return 0; }
  u8 *start = p; lin = xalloc((N + 1) * sizeof(S)); lout = xalloc((N + 1) * sizeof(S)); lab = xalloc((N + 1) * sizeof *lab); hdr = xalloc(N + 1); lead = xalloc(N + 1); isext = xalloc(N + 1); nfx = 0;
  u16 *us = malloc(1024 * 2); int def; u8 *depth = xalloc(N + 1); int NR = nv; u64 *wt = xalloc(NR * 8);
  // sauts, en-têtes de boucle, profondeur
  #define EDGE(t_) { int q = (t_); lead[q] = 1; if (q <= i) { if (!hdr[q]) hdr[q] = 1; for (int k = q; k <= i; k++) if (depth[k] < 6) depth[k]++; } }
  for (int i = 0; i < N; i++) { Ins *x = &I[i]; if (x->op >= IJEQ && x->op <= JMP) EDGE(i + x->t) else if (x->op == GUARD || x->op == GUARDV) EDGE(i + x->b) else if (x->op == TSWITCH || x->op == LSWITCH) { Switch *s = x->p; EDGE(i + s->def) for (u32 k = 0; k < s->n; k++) EDGE(i + s->t[x->op == TSWITCH ? k : 2 * k + 1]) }
    if (HASARGS(x->op)) for (int k = 0; k < x->c; k++) isext[++i] = 1; }
  for (int h = 0; h < m->nex; h++) lead[map0[m->ht[h]]] = 1;
  // les registres virtuels les plus utilisés
  for (int i = 0; i < N; i++) { if (isext[i]) continue; int n = ud(&I[i], &def, us); u64 w = 1ull << (3 * depth[i]); if (def >= 0) wt[def] += w; for (int k = 0; k < n; k++) wt[us[k]] += w; }
  nc = 0; for (int v = 0; v < NR; v++) cidx[v] = -1;
  while (nc < NC) { int b = -1; for (int v = 0; v < NR; v++) if (wt[v] && cidx[v] < 0 && (b < 0 || wt[v] > wt[b])) b = v; if (b < 0) break; cidx[b] = nc; cv[nc++] = b; }
  // vivacité
  written = 0; for (int ch = 1; ch;) { ch = 0; for (int i = N - 1; i >= 0; i--) { if (isext[i]) continue; Ins *x = &I[i]; int o = x->op, nx = i + 1 + (HASARGS(o) ? x->c : 0); S s = 0;
      if (!(o == JMP || o == TSWITCH || o == LSWITCH || o == RET || o == RETV || o == THROW)) s = lin[nx];
      if (o >= IJEQ && o <= JMP) s |= lin[i + x->t]; else if (o == GUARD || o == GUARDV) s |= lin[i + x->b]; else if (o == TSWITCH || o == LSWITCH) { Switch *w = x->p; s |= lin[i + w->def]; for (u32 k = 0; k < w->n; k++) s |= lin[i + w->t[o == TSWITCH ? k : 2 * k + 1]]; }
      lout[i] = s; int n = ud(x, &def, us); if (def >= 0) { s &= ~BIT(def); written |= BIT(def); } for (int k = 0; k < n; k++) s |= BIT(us[k]); if (m->nex) s |= handlers(i); if (s != lin[i]) { lin[i] = s; ch = 1; } } }
  // interférences puis coloration par poids décroissant
  S adj[NC] = {0}; i8 hint[NC]; memset(hint, -1, NC);
  #define CLIQUE(s_) for (S s = (s_), q = s; q; q &= q - 1) adj[sctz(q)] |= s;
  CLIQUE(lin[0]) for (int h = 0; h < m->nex; h++) { CLIQUE(lin[map0[m->ht[h]]]) if (cidx[m->excreg] >= 0) written |= BIT(m->excreg); }
  for (int i = 0; i < N; i++) { if (isext[i]) continue; ud(&I[i], &def, us); if (def < 0 || cidx[def] < 0) continue; int c = cidx[def]; S s = lout[i]; if (I[i].op == MOV && cidx[I[i].b] >= 0) { int e = cidx[I[i].b]; s &= ~((S)1 << e); hint[c] = e; hint[e] = c; } adj[c] |= s; for (; s; s &= s - 1) adj[sctz(s)] |= (S)1 << c; }
  memset(rg, -1, NC);
  for (int c = 0; c < nc; c++) { int f = FP(cv[c]); u32 bad = 0; for (S s = adj[c] & ~((S)1 << c); s; s &= s - 1) { int e = sctz(s); if (rg[e] >= 0 && FP(cv[e]) == f) bad |= 1u << rg[e]; }
    if (hint[c] >= 0 && rg[(int)hint[c]] >= 0 && FP(cv[(int)hint[c]]) == f && !(bad >> rg[(int)hint[c]] & 1)) { rg[c] = rg[(int)hint[c]]; continue; }
    if (f) { for (int r = 2; r < 16; r++) if (!(bad >> r & 1)) { rg[c] = r; break; } } else for (u32 k = 0; k < sizeof GP; k++) if (!(bad >> GP[k] & 1)) { rg[c] = GP[k]; break; } }
  u32 *jm = xalloc((m->nins + 1) * 4); alwaysnn = !(m->flags & ACC_STATIC) && !(written & BIT(0)) ? BIT(0) : 0; nn = 0;
  // émission
  u8 *entry = p; reload(lin[0]);
  for (int i = 0; i < N; i++) { if (isext[i]) continue; Ins *x = &I[i];
    if (lead[i]) nn = 0; if (hdr[i]) while ((u64)p & 15) b1(0x90);
    lab[i] = p; if (hdr[i]) { alui(0, 5, R14, 1); jexit(8, i); }
    if ((x->op == MOV || x->op == LDC || (x->op >= IADDI && x->op <= ISUBI) || x->op == I2L) && cidx[x->a] >= 0 && !(lout[i] & BIT(x->a))) continue; // code mort
    emit1(x, i); }
  // points d'entrée depuis l'interpréteur : début, boucles, retours d'appel
  jm[0] = entry - base;
  for (int i = 0; i < m->nins; i++) { Ins *x = &m->ins[i]; int r = i, c = x->op >= INVS && x->op <= INVI; if (c) r = i + 1 + x->c; else if (!i || !hdr[map0[i]] || ctx[map0[i]]) { if (HASARGS(x->op)) i += x->c; continue; }
    if (!jm[r]) { jm[r] = p - base; reload(lin[map0[r]]); fix(jcc32(-1), map0[r], 0); } if (HASARGS(x->op)) i += x->c; }
  // sorties
  u8 **xs = xalloc((N + 1) * 2 * sizeof *xs);
  for (int k = 0; k < nfx; k++) { Fix f = fx[k]; u8 *t; if (f.kind == 0 || f.kind == 3) t = lab[f.to]; else { u8 **e = &xs[f.to * 2 + f.kind - 1]; if (!*e) { *e = p; int c = ctx[f.to]; if (f.kind == 1) { spill(lin[f.to]); frames(c); } if (c) { stimm(R15, VMO(outer), M); alui(1, 0, BX, cx[c].base * 8); } movi(AX, (u64)org[f.to]); b1(0xE9); d4(xcommon - (p + 4)); } t = *e; }
    if (f.kind == 3) memcpy(f.at - 8, &t, 8); else { i32 r = t - f.at; memcpy(f.at - 4, &r, 4); } }
  m->jmap = jm; m->jcode = entry; if (vm.trace > 1) fprintf(stderr, "[jit] %s.%s %d ins -> %d o (%d reg)\n", m->cls->name, m->name, m->nins, (int)(p - start), nc);
  free(lin); free(lout); free(lab); free(hdr); free(lead); free(isext); free(us); free(depth); free(wt); free(xs); return 1;
}

int jit_init(void) {
  base = p = mmap(0, CODESZ, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); if (base == MAP_FAILED) { vm.jit = 0; base = p = 0; return 0; } end = p + CODESZ;
  // trampoline C -> JIT(code, R, vm)
  static const u8 push[] = { 0x53, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57 }, pop[] = { 0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x5D, 0x5B, 0xC3 };
  memcpy(p, push, sizeof push); p += sizeof push; alui(1, 5, SP, 8); rr(1, 0, 0x8B, R15, DX); rr(1, 0, 0x8B, BX, SI); rm(0, 0, 0x8B, R14, R15, VMO(budget)); rm(1, 0, 0x89, SP, R15, VMO(sp)); rr(0, 0, 0xFF, 2, DI);
  rm(1, 0, 0x89, AX, R15, VMO(ret)); rm(1, 0, 0x89, BX, R15, VMO(R)); movi(AX, 2);
  epilogue = p; rm(0, 0, 0x89, R14, R15, VMO(budget)); alui(1, 0, SP, 8); memcpy(p, pop, sizeof pop); p += sizeof pop;
  #define TOEPI(c) rm(1, 0, 0x89, BX, R15, VMO(R)); rm(1, 0, 0x8B, SP, R15, VMO(sp)); movi(AX, c); b1(0xE9); d4(epilogue - (p + 4));
  xcommon = p; rm(1, 0, 0x89, AX, R15, VMO(pc)); TOEPI(0)
  jstub_enter = p; TOEPI(1)
  jstub_native = p; rm(0, 0, 0x89, R14, R15, VMO(budget)); rr(1, 0, 0x89, BX, DI); ccall(jnative); u8 *x = jcc8(5); rm(1, 0, 0x8B, AX, R15, VMO(ret)); rm(1, 0, 0x8B, BX, BX, -8); b1(0xC3); here(x); rm(1, 0, 0x8B, BX, BX, -8); TOEPI(3)
  return 1;
}
#endif
