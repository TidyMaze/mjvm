// Interpréteur (goto calculés), exceptions, ordonnanceur de threads verts.
#include "jvm.h"
const char *opfmt[] = {
#define X(n,f) f,
OPS(X)
#undef X
}, *opname[] = {
#define X(n,f) #n,
OPS(X)
#undef X
};
#define SLICE 200000
u8 *jstub_enter, *jstub_native;
static inline i32 d2i(double d) { return d != d ? 0 : d >= 2147483647.0 ? 2147483647 : d <= -2147483648.0 ? (-2147483647 - 1) : (i32)d; }
static inline i64 d2l(double d) { return d != d ? 0 : d >= 9223372036854775807.0 ? INT64_MAX : d <= -9223372036854775808.0 ? INT64_MIN : (i64)d; }

// ---- Verrous : dans l'en-tête de l'objet
#define TID(o) ((o)->lw >> 20)
int lock(Obj *o) { u32 t = TID(o); if (!t) { o->lw |= vm.cur->id << 20; return 1; } if (t == vm.cur->id) { o->lw += 4; return 1; }
  vm.cur->state = T_BLOCKED; vm.cur->wobj = o; vm.resched = 1; return 0; }
int unlock(Obj *o) { if (TID(o) != vm.cur->id) return 0; if (o->lw & 0xFFFFC) o->lw -= 4; else o->lw &= 0xFFFFF; return 1; }
void wakeall(Obj *o) { for (Thread *t = vm.threads; t; t = t->next) if (t->state == T_WAITING && t->wobj == o) t->state = T_RELOCK; }

int needinit(Class *k, Method **T);
static Ins base_main[8], base_thr[8]; static Method mbase = { .name = "<base>", .nregs = 2 , .desc = "()V" };
static void unwind_base_init(void) {
  Method *run = findm(vm.Thread_, sym("run", -1), sym("()V", -1)), *unc = findm(vm.Thread_, sym("uncaught", -1), sym("(Ljava/lang/Throwable;)V", -1));
  for (int i = 0; i < 2; i++) { Ins *b = i ? base_thr : base_main; b[0] = (Ins){ i ? INVV : INVSC, NOREG, 1, 1 }; if (i) b[0].m = run; b[2].op = THEND; b[4] = (Ins){ INVS, NOREG, 1, 1 }; b[4].m = unc; b[6].op = THEND; }
  mbase.cls = vm.Thread_; }
Thread *newthread(Obj *o) {
  static u8 usedid[4096]; u32 id = 0;
  if (o) for (Thread **pp = &vm.threads; *pp;) { Thread *t = *pp; if (t->state == T_DEAD && t != vm.cur) { *pp = t->next; usedid[t->id] = 0; free(t); } else pp = &t->next; }
  for (id = 1; id < 4096 && usedid[id]; id++); if (id == 4096) { throwc("java/lang/OutOfMemoryError", "unable to create native thread"); return 0; } usedid[id] = 1;
  Thread *t = xalloc(sizeof *t); t->id = id; t->obj = o; size_t z = o ? 1u << 17 : 1u << 19; // 1 Mo par thread, 4 Mo pour main
  t->stack = malloc(z * 8); t->limit = t->stack + z - 2048; t->R = t->stack + FHS; FM(t->R) = &mbase; FPC(t->R) = o ? base_thr : base_main; FPREV(t->R) = 0; t->R[0].a = o; t->R[1].a = 0;
  t->next = vm.threads; vm.threads = t; return t; }

static const char *cname(Class *k) { static char b[4][512]; static int i; char *r = b[i++ & 3]; snprintf(r, 512, "%s", k->name); for (char *p = r; *p; p++) if (*p == '/') *p = '.'; return r; }
#define NULLP(o) if (UNLIKELY(!(o))) { throwc("java/lang/NullPointerException", 0); return 1; }
static int typesw(Obj *o, int from, Val *L) { if (!o) return -1; int nl = L[0].i;
  for (int i = from; i < nl; i++) { Val *v = &L[1 + 2 * i];
    if (v[0].i == 7) { if (subclass(o->cls, v[1].p)) return i; }
    else if (v[0].i == 3) { static Class *I, *Ch; if (!I) I = load("java/lang/Integer"), Ch = load("java/lang/Character"); if (o->cls == I ? FLD(o, HDR, i32) == v[1].i : o->cls == Ch && FLD(o, HDR, u16) == v[1].i) return i; }
    else if (v[0].i == 8 && o->cls == vm.String && intern(o) == v[1].a) return i; }
  return nl; }
void concat(Val *R, Ins *pc);
static Obj *multi(Class *k, Val *R, u16 *as, int d, int nd) {
  i32 len = R[as[d]].i; Obj *a = newarr(k, len); if (!a) return 0;
  if (d + 1 < nd) for (i32 i = 0; i < len; i++) if (!(ARR(a, Obj *)[i] = multi(k->elem, R, as, d + 1, nd))) return 0;
  return a; }

// Opérations lourdes, partagées interpréteur / JIT. 0 = ok ; 1 = exception posée ou thread bloqué (sans effet de bord)
int slowop(Val *R, Ins *pc) {
  #define A R[pc->a]
  #define B R[pc->b]
  #define C_ R[pc->c]
  switch (pc->op) {
  case NEW: { Obj *o = alloc(pc->k, pc->k->isize); if (!o) goto oom; A.a = o; return 0; }
  case NEWARR: { i32 n = B.i; if (n < 0) { throwc("java/lang/NegativeArraySizeException", "%d", n); return 1; } Obj *o = newarr(pc->k, n); if (!o) goto oom; A.a = o; return 0; }
  case MULTI: { u16 *as = (u16 *)(pc + 1); for (int i = 0; i < pc->b; i++) if (R[as[i]].i < 0) { throwc("java/lang/NegativeArraySizeException", "%d", R[as[i]].i); return 1; }
    Obj *o = multi(pc->k, R, as, 0, pc->b); if (!o) goto oom; A.a = o; return 0; }
  case CAST: if (A.a && !subclass(A.a->cls, pc->k)) { throwc("java/lang/ClassCastException", "class %s cannot be cast to class %s", cname(A.a->cls), cname(pc->k)); return 1; } return 0;
  case INST: A.i = B.a && subclass(B.a->cls, pc->k); return 0;
  case AST_A: if (A.a && !subclass(A.a->cls, B.a->cls->elem)) { throwc("java/lang/ArrayStoreException", "%s", cname(A.a->cls)); return 1; } ARR(B.a, Obj *)[C_.i] = A.a; return 0;
  case FREM: A.f = fmodf(B.f, C_.f); return 0;
  case DREM: A.d = fmod(B.d, C_.d); return 0;
  case LCMP: A.i = (B.j > C_.j) - (B.j < C_.j); return 0;
  case FCMPL: A.i = B.f > C_.f ? 1 : B.f == C_.f ? 0 : -1; return 0;
  case FCMPG: A.i = B.f < C_.f ? -1 : B.f == C_.f ? 0 : 1; return 0;
  case DCMPL: A.i = B.d > C_.d ? 1 : B.d == C_.d ? 0 : -1; return 0;
  case DCMPG: A.i = B.d < C_.d ? -1 : B.d == C_.d ? 0 : 1; return 0;
  case F2I: A.i = d2i(B.f); return 0;
  case F2L: A.j = d2l(B.f); return 0;
  case D2I: A.i = d2i(B.d); return 0;
  case D2L: A.j = d2l(B.d); return 0;
  case MONIN: NULLP(A.a); return !lock(A.a);
  case MONOUT: NULLP(A.a); if (!unlock(A.a)) { throwc("java/lang/IllegalMonitorStateException", 0); return 1; } return 0;
  case SYNCIN: return !lock(FM(R)->flags & ACC_STATIC ? mirror(FM(R)->cls) : R[0].a);
  case SYNCOUT: unlock(FM(R)->flags & ACC_STATIC ? mirror(FM(R)->cls) : R[0].a); return 0;
  case CONCAT: concat(R, pc); return 0;
  case MKLAM: { Class *k = pc->k; Obj *o = alloc(k, k->isize); if (!o) goto oom; u16 *as = (u16 *)(pc + 1);
    for (int i = 0; i < k->nf; i++) { Val v = R[*as]; u32 f = k->fields[i].off; char t = *k->fields[i].desc; as += t == 'J' || t == 'D' ? 2 : 1;
      switch (tsize(t)) { case 1: FLD(o, f, u8) = v.i; break; case 2: FLD(o, f, u16) = v.i; break; case 4: FLD(o, f, u32) = v.i; break; default: FLD(o, f, u64) = v.u; } }
    A.a = o; return 0; }
  case TYPESW: A.i = typesw(B.a, C_.i, pc->p); return 0;
  }
  fprintf(stderr, "mjvm: slowop %s\n", opname[pc->op]); exit(1);
oom: if (vm.gcbytes > 1 << 20) { vm.gcbytes = ~0ull; return 1; }  // force un GC puis rejoue l'instruction
  throwc("java/lang/OutOfMemoryError", "Java heap space"); return 1;
}
#undef A
#undef B
#undef C_

// ---- Ordonnanceur
static i64 slice_end; static int idle_ms;
int jtick(void) { // JIT WASM, tous les TICK tours : 1 = rendre la main (autre thread, ou fin de tranche)
  int o = 0; for (Thread *t = vm.threads; t; t = t->next) o |= t != vm.cur && t->state != T_DEAD; vm.budget = SLICE; if (!o && (!slice_end || now_ns() < slice_end)) return 0; vm.budget = 0; return 1; }
static Thread *pick(void) {
  i64 now = 0, best = INT64_MAX; Thread *s = vm.cur && vm.cur->next ? vm.cur->next : vm.threads, *t = s;
  if (!t) return 0;
  do {
    if ((t->state == T_SLEEP || t->state == T_WAITING) && t->wake) { if (!now) now = now_ns(); if (now >= t->wake) t->state = t->state == T_SLEEP ? T_RUN : T_RELOCK; else if (t->wake < best) best = t->wake; }
    if (t->state == T_BLOCKED && !TID(t->wobj)) { t->state = T_RUN; t->wobj = 0; }
    if (t->state == T_RELOCK && !TID(t->wobj)) { t->wobj->lw |= t->id << 20 | t->cnt; t->cnt = 0; t->wobj = 0; t->wake = 0; t->state = T_RUN; }
    if (t->state == T_RUN) return t;
    t = t->next ? t->next : vm.threads;
  } while (t != s);
  if (best == INT64_MAX) idle_ms = -1; else { i64 d = (best - now + 999999) / 1000000; idle_ms = d > 1000000 ? 1000000 : d < 1 ? 1 : d; }
  return 0; }

// Exécute jusqu'à la fin (0), la fin de tranche (-1) ou l'inactivité (ms à attendre). -2 : interblocage.
int vm_run(int slice_ms) {
  static void *L[] = {
#define X(n,f) &&L_##n,
OPS(X)
#undef X
  };
  register Val *R; register Ins *pc; Method *m, *T; Val *nR; Val rv; void *je;
  if (slice_ms) slice_end = now_ns() + slice_ms * 1000000ll;
  goto resched;
#define NEXT goto *L[pc->op]
#define OP(n) L_##n:
#define A R[pc->a]
#define B R[pc->b]
#define C R[pc->c]
#define FIN pc++; NEXT
#define THROWC(...) do { FPC(R) = pc; vm.R = R; throwc(__VA_ARGS__); goto throw_; } while (0)
#define CHK(o) if (UNLIKELY(!(o))) goto npe
#define JUMP(cond) { if (cond) { i32 o = pc->t; pc += o; if (o <= 0) goto backedge; NEXT; } FIN; }
#define SLOW FPC(R) = pc; vm.R = R; if (UNLIKELY(slowop(R, pc))) goto trap;
#define GCPOINT if (UNLIKELY(vm.gcbytes > vm.gclimit)) { FPC(R) = pc; vm.cur->R = R; gc(); }

  OP(NOP) FIN; OP(MOV) A = B; FIN; OP(LDC) A.u = pc->u; FIN;
#define I3(n,e) OP(I##n) { i32 x = B.i, y = C.i; A.i = e; FIN; } OP(I##n##I) { i32 x = B.i, y = pc->i; A.i = e; FIN; }
#define L3(n,e) OP(L##n) { i64 x = B.j, y = C.j; A.j = e; FIN; } OP(L##n##I) { i64 x = B.j, y = pc->i; A.j = e; FIN; }
#define SH(n,e,U) OP(I##n) { i32 x = B.i, y = C.i & 31; A.i = (i32)((u32)0 + (e(i32, u32))); FIN; } OP(I##n##I) { i32 x = B.i, y = pc->i & 31; A.i = (i32)(e(i32, u32)); FIN; } \
  OP(L##n) { i64 x = B.j; int y = C.i & 63; A.j = (i64)(e(i64, u64)); FIN; } OP(L##n##I) { i64 x = B.j; int y = pc->i & 63; A.j = (i64)(e(i64, u64)); FIN; }
#define E_SHL(s,u) (u)x << y
#define E_SHR(s,u) x >> y
#define E_USHR(s,u) (u)x >> y
  I3(ADD, x + y) I3(SUB, x - y) I3(MUL, x * y) I3(AND, x & y) I3(OR, x | y) I3(XOR, x ^ y)
  L3(ADD, x + y) L3(SUB, x - y) L3(MUL, x * y) L3(AND, x & y) L3(OR, x | y) L3(XOR, x ^ y)
  SH(SHL, E_SHL,) SH(SHR, E_SHR,) SH(USHR, E_USHR,)
#define DV(n,T_,f,e) OP(n) { T_ x = B.f, y = C.f; if (UNLIKELY(!y)) goto divz; A.f = e; FIN; } OP(n##I) { T_ x = B.f, y = pc->i; A.f = e; FIN; }
  DV(IDIV, i32, i, y == -1 ? -x : x / y) DV(IREM, i32, i, y == -1 ? 0 : x % y) DV(LDIV, i64, j, y == -1 ? -x : x / y) DV(LREM, i64, j, y == -1 ? 0 : x % y)
#define F3(n,o) OP(F##n) A.f = B.f o C.f; FIN; OP(D##n) A.d = B.d o C.d; FIN;
  F3(ADD, +) F3(SUB, -) F3(MUL, *) F3(DIV, /)
  OP(INEG) A.i = -B.i; FIN; OP(LNEG) A.j = -B.j; FIN; OP(FNEG) A.f = -B.f; FIN; OP(DNEG) A.d = -B.d; FIN; OP(DSQRT) A.d = sqrt(B.d); FIN;
  OP(I2L) A.j = B.i; FIN; OP(I2F) A.f = B.i; FIN; OP(I2D) A.d = B.i; FIN; OP(L2I) A.i = (i32)B.j; FIN; OP(L2F) A.f = B.j; FIN; OP(L2D) A.d = B.j; FIN;
  OP(F2D) A.d = B.f; FIN; OP(D2F) A.f = B.d; FIN; OP(I2B) A.i = (i8)B.i; FIN; OP(I2C) A.i = (u16)B.i; FIN; OP(I2S) A.i = (i16)B.i; FIN;
  OP(F2I) A.i = d2i(B.f); FIN; OP(F2L) A.j = d2l(B.f); FIN; OP(D2I) A.i = d2i(B.d); FIN; OP(D2L) A.j = d2l(B.d); FIN;
  OP(LCMP) OP(FCMPL) OP(FCMPG) OP(DCMPL) OP(DCMPG) OP(FREM) OP(DREM) OP(TYPESW) slowop(R, pc); FIN;
#define JC(n,o) OP(IJ##n) JUMP(A.i o B.i) OP(IJ##n##I) JUMP(A.i o pc->i) OP(LJ##n) JUMP(A.j o B.j) OP(LJ##n##I) JUMP(A.j o (i64)pc->i)
  JC(EQ, ==) JC(NE, !=) JC(LT, <) JC(GE, >=) JC(GT, >) JC(LE, <=)
#define JF(p,f) OP(p##JLT) JUMP(A.f < B.f) OP(p##JNLT) JUMP(!(A.f < B.f)) OP(p##JLE) JUMP(A.f <= B.f) OP(p##JNLE) JUMP(!(A.f <= B.f)) OP(p##JEQ) JUMP(A.f == B.f) OP(p##JNE) JUMP(A.f != B.f)
  JF(F, f) JF(D, d)
  OP(AJEQ) JUMP(A.a == B.a) OP(AJNE) JUMP(A.a != B.a) OP(AJNULL) JUMP(!A.a) OP(AJNNULL) JUMP(A.a) OP(JMP) JUMP(1)
  OP(TSWITCH) { Switch *s = pc->p; u32 i = (u32)A.i - s->lo; i32 o = i < s->n ? s->t[i] : s->def; pc += o; if (o < 0) goto backedge; NEXT; }
  OP(LSWITCH) { Switch *s = pc->p; i32 v = A.i, lo = 0, hi = s->n - 1, o = s->def; while (lo <= hi) { i32 q = (lo + hi) >> 1; if (s->t[2 * q] == v) { o = s->t[2 * q + 1]; break; } if (s->t[2 * q] < v) lo = q + 1; else hi = q - 1; } pc += o; if (o < 0) goto backedge; NEXT; }

  OP(ARRLEN) { Obj *o = B.a; CHK(o); A.i = o->len; FIN; }
#define AL(s,T_,f) OP(ALD_##s) { Obj *o = B.a; CHK(o); u32 i = C.i; if (UNLIKELY(i >= o->len)) goto oob; A.f = ARR(o, T_)[i]; FIN; } \
  OP(AST_##s) { Obj *o = B.a; CHK(o); u32 i = C.i; if (UNLIKELY(i >= o->len)) goto oob; ARR(o, T_)[i] = A.f; FIN; }
#define GP(s,T_,f) OP(GETF_##s) { Obj *o = B.a; CHK(o); A.f = FLD(o, pc->i, T_); FIN; } OP(PUTF_##s) { Obj *o = B.a; CHK(o); FLD(o, pc->i, T_) = A.f; FIN; }
#define ALL(q) q(B, i8, i) q(C, u16, i) q(S, i16, i) q(I, i32, i) q(J, i64, j) q(F, float, f) q(D, double, d)
  ALL(AL) ALL(GP) GP(A, Obj *, a)
  OP(ALD_A) { Obj *o = B.a; CHK(o); u32 i = C.i; if (UNLIKELY(i >= o->len)) goto oob; A.a = ARR(o, Obj *)[i]; FIN; }
  OP(AST_A) { Obj *o = B.a, *v = A.a; CHK(o); u32 i = C.i; if (UNLIKELY(i >= o->len)) goto oob; if (v && v->cls != o->cls->elem && o->cls->elem != vm.Object) { SLOW } else ARR(o, Obj *)[i] = v; FIN; }
  OP(GETS) A = *(Val *)pc->p; FIN; OP(PUTS) *(Val *)pc->p = A; FIN;
  OP(NEW) GCPOINT { Class *k = pc->k; Obj *o = alloc(k, k->isize); if (UNLIKELY(!o)) { SLOW } else A.a = o; FIN; }
  OP(CAST) { Obj *o = A.a; if (o && o->cls != pc->k) { SLOW } FIN; }
  OP(INST) { Obj *o = B.a; A.i = o && subclass(o->cls, pc->k); FIN; }
  OP(NEWARR) GCPOINT SLOW FIN;
  OP(MONIN) OP(MONOUT) OP(SYNCIN) OP(SYNCOUT) SLOW FIN;
  OP(CONCAT) OP(MKLAM) OP(MULTI) GCPOINT SLOW pc += 1 + pc->c; NEXT;

  // ---- Appels
  OP(INVSP) if (UNLIKELY(!R[*(u16 *)(pc + 1)].a)) goto npe; /* fallthrough */
  OP(INVS) T = pc->m;
  call: nR = R + m->nregs + FHS; { u16 *as = (u16 *)(pc + 1); Val *d = nR; for (int i = pc->b; i > 0; i--) *d++ = R[*as++]; }
  enter: FPC(R) = pc;
    if (T->fn) { vm.R = R; rv = T->fn(nR);
      native_done: if (UNLIKELY(vm.exc != 0)) goto throw_; if (pc->a != NOREG) A = rv; pc += 1 + pc->c; if (UNLIKELY(vm.resched)) { FPC(R) = pc; vm.cur->R = R; goto resched; } goto resume; }
    if (UNLIKELY(!T->ins)) { if (!T->code) THROWC("java/lang/AbstractMethodError", "%s.%s", T->cls->name, T->name); translate(T); }
    if (UNLIKELY(nR + T->nregs > vm.limit)) THROWC("java/lang/StackOverflowError", 0);
    FM(nR) = T; FPREV(nR) = R; R = nR; m = T; pc = T->ins;
#ifdef JIT
    if (T->jmap) { je = T->jcode; goto jit; }
    if (UNLIKELY(++T->hot > HOT) && vm.jit && !T->nojit && jit_compile(T)) { je = T->jcode; goto jit; }
#endif
    NEXT;
  OP(INVV) { Obj *o = R[*(u16 *)(pc + 1)].a; CHK(o); T = o->cls->vt[pc->m->vidx]; goto call; }
  OP(INVI) { Obj *o = R[*(u16 *)(pc + 1)].a; CHK(o); ICall *ic = pc->p; if (LIKELY(ic->e[0].k == o->cls)) T = ic->e[0].m; else if (!(T = icfind(ic, o->cls))) THROWC("java/lang/IncompatibleClassChangeError", "%s", ic->im->name); goto call; }
  OP(RET) R = FPREV(R); m = FM(R); pc = FPC(R); pc += 1 + pc->c; goto resume;
  OP(RETV) rv = A; R = FPREV(R); m = FM(R); pc = FPC(R); if (pc->a != NOREG) A = rv; pc += 1 + pc->c; /* fallthrough */
  resume:
#ifdef JIT
    if (m->jmap) { u32 o = m->jmap[pc - m->ins]; if (o) { je = jit_addr(m, o); goto jit; } }
#endif
    NEXT;
  OP(THROW) { Obj *o = A.a; CHK(o); FPC(R) = pc; vm.exc = o; goto throw_; }
  OP(GCHK) OP(GUARD) OP(GUARDV) abort();
  OP(CLDONE) m->cls->state = C_DONE; m->cls->initby = 0; R = FPREV(R); m = FM(R); pc = FPC(R); NEXT;
  OP(THEND) { Thread *t = vm.cur; t->state = T_DEAD; free(t->stack); t->stack = 0; if (t->obj) wakeall(t->obj); goto resched; }

  // ---- Résolution paresseuse
  #define CLS(k,i) Class *k = cpclass(m->cls, i); if (!k) goto throw_;
  #define INITED(k) if (UNLIKELY((k)->state != C_DONE)) { Class *q = (k); FPC(R) = pc; if (needinit(q, &T)) goto clinit; if (vm.resched) { vm.cur->R = R; goto resched; } if (vm.exc) goto throw_; }
  OP(RGETS) OP(RPUTS) { FPC(R) = pc; vm.R = R; CP *c = &m->cls->cp[pc->i]; CLS(k, c->x) CP *cp = m->cls->cp; Field *f = findf(k, cp[cp[c->y].x].s, cp[cp[c->y].y].s); if (!f) THROWC("java/lang/NoSuchFieldError", "%s", cp[cp[c->y].x].s);
    INITED(f->cls); if (f->cls->state == C_DONE) { pc->op = pc->op == RGETS ? GETS : PUTS; pc->p = &f->sv; m->exits++; NEXT; } if (pc->op == RGETS) A = f->sv; else f->sv = A; FIN; }
  OP(RGETF) OP(RPUTF) { FPC(R) = pc; vm.R = R; CP *c = &m->cls->cp[pc->i], *cp = m->cls->cp; CLS(k, c->x) Field *f = findf(k, cp[cp[c->y].x].s, cp[cp[c->y].y].s); if (!f) THROWC("java/lang/NoSuchFieldError", "%s", cp[cp[c->y].x].s);
    pc->op = (pc->op == RGETF ? GETF_B : PUTF_B) + tsuf(*f->desc); pc->i = f->off; m->exits++; NEXT; }
  OP(RNEW) { FPC(R) = pc; vm.R = R; Class *k = pc->b ? pc->k : cpclass(m->cls, pc->i); if (!k) goto throw_; if (k->flags & (ACC_ABSTRACT | ACC_INTERFACE)) THROWC("java/lang/InstantiationError", "%s", k->name);
    INITED(k); if (k->state == C_DONE) { pc->k = k; pc->op = NEW; m->exits++; NEXT; } GCPOINT A.a = alloc(k, k->isize); FIN; }
  OP(RNEWARR) { FPC(R) = pc; vm.R = R; CLS(k, pc->i) pc->k = arrayof(k); pc->op = NEWARR; m->exits++; NEXT; }
  OP(RMULTI) { FPC(R) = pc; vm.R = R; CLS(k, pc->i) pc->k = k; pc->op = MULTI; m->exits++; NEXT; }
  OP(RCAST) { FPC(R) = pc; vm.R = R; if (!A.a) { FIN; } CLS(k, pc->i) pc->k = k; pc->op = CAST; m->exits++; NEXT; }
  OP(RINST) { FPC(R) = pc; vm.R = R; CLS(k, pc->i) pc->k = k; pc->op = INST; m->exits++; NEXT; }
  OP(RCLS) { FPC(R) = pc; vm.R = R; CLS(k, pc->i) pc->u = 0; pc->p = mirror(k); pc->op = LDC; m->exits++; NEXT; }
  OP(RINV) { FPC(R) = pc; vm.R = R; CP *cp = m->cls->cp, *c = &cp[pc->i]; int o = pc->t; CLS(k, c->x) const char *n = cp[cp[c->y].x].s; T = findm(k->elem ? vm.Object : k, n, cp[cp[c->y].y].s);
    if (!T) THROWC("java/lang/NoSuchMethodError", "%s.%s%s", k->name, n, cp[cp[c->y].y].s);
    int fin = (T->flags & (ACC_PRIVATE | ACC_FINAL)) || (T->cls->flags & ACC_FINAL);
    if (o == 184) pc->op = INVSC; else if (o == 183 || fin) pc->op = INVSP; else if (T->cls->flags & ACC_INTERFACE) { ICall *ic = xalloc(sizeof *ic); ic->im = T; pc->p = ic; pc->op = INVI; m->exits++; NEXT; } else pc->op = INVV;
    pc->u = 0; pc->m = T; m->exits++; NEXT; }
  OP(INVSC) { FPC(R) = pc; vm.R = R; T = pc->m; INITED(T->cls); T = pc->m; if (T->cls->state == C_DONE) { pc->op = INVS; m->exits++; } goto call; }
  OP(RINDY) { FPC(R) = pc; vm.R = R; CP *cp = m->cls->cp, *id = &cp[pc->i]; u8 *b = m->cls->bsm; for (int i = id->x; i--;) b += 4 + 2 * U2(b + 2);
    Class *k = mklambda(m->cls, cp[cp[id->y].x].s, cp[cp[id->y].y].s, b); if (!k) goto throw_; m->exits++;
    if (!pc->b) { Obj *o = alloc(k, k->isize); addroot(o); pc->u = 0; pc->p = o; pc->op = LDC; pc->c = 'A'; } else { pc->k = k; pc->op = MKLAM; } NEXT; }

  clinit: // T = <clinit> à exécuter, puis on rejoue l'instruction courante
    nR = R + m->nregs + FHS; if (!T->ins) translate(T); if (nR + T->nregs > vm.limit) THROWC("java/lang/StackOverflowError", 0);
    FM(nR) = T; FPREV(nR) = R; R = nR; m = T; pc = T->ins; NEXT;

  backedge:
    if (UNLIKELY(--vm.budget <= 0)) { FPC(R) = pc; vm.cur->R = R; goto resched; }
#ifdef JIT
    if (m->jmap) { u32 o = m->jmap[pc - m->ins]; if (o) { je = jit_addr(m, o); goto jit; } m->hot++; } // boucle interne sans entrée (WASM) : rapproche la recompilation
    else if (UNLIKELY(++m->hot > HOT) && vm.jit && !m->nojit) { jit_compile(m); }
#endif
    NEXT;
#ifdef JIT
  jit:
    if (UNLIKELY(m->exits > 0 && m->hot > HOT + (60u << m->gen)) && !m->nojit) { // recompile une fois les instructions résolues
      u32 idx = pc - m->ins; if (!jit_compile(m)) { m->jcode = jstub_enter; NEXT; } je = idx ? jit_addr(m, m->jmap[idx]) : m->jcode; if (idx && !m->jmap[idx]) NEXT; }
    switch (jit_enter(je, R)) {
    case 0: R = vm.R; pc = vm.pc; m = FM(R); if (vm.outer) { if (pc->op >= RGETF) vm.outer->exits++; vm.outer->hot++; vm.outer = 0; } /* sortie depuis un corps intégré */ if (UNLIKELY(vm.budget <= 0)) { FPC(R) = pc; vm.cur->R = R; goto resched; } m->hot++; NEXT;
    case 1: nR = vm.R; T = FM(nR); R = FPREV(nR); m = FM(R); pc = FPC(R); goto enter;
    case 2: R = vm.R; m = FM(R); pc = FPC(R); if (pc->a != NOREG) A = vm.ret; pc += 1 + pc->c; goto resume;
    default: R = vm.R; m = FM(R); pc = FPC(R); rv = vm.ret; goto native_done;
    }
#endif

  divz: THROWC("java/lang/ArithmeticException", "/ by zero");
  npe: THROWC("java/lang/NullPointerException", 0);
  oob: { i32 i = C.i, n = B.a->len; THROWC("java/lang/ArrayIndexOutOfBoundsException", "Index %d out of bounds for length %d", i, n); }
  trap: if (!vm.exc) { vm.cur->R = R; goto resched; } /* bloqué : l'instruction sera rejouée */ /* fallthrough */
  throw_: {
    Obj *x = vm.exc; vm.exc = 0; pc = FPC(R);
    for (;;) {
      m = FM(R);
      if (m == &mbase) { Ins *b = pc >= base_thr && pc < base_thr + 8 ? base_thr : base_main; if (pc >= b + 4) { pc = b + 6; NEXT; } R[0].a = x; pc = b + 4; NEXT; }
      int p = m->bpc[pc - m->ins], h = -1;
      for (int i = 0; i < m->nex; i++) { Exc *e = &m->ex[i]; if (p < e->s || p >= e->e) continue;
        if (e->type) { Class *k = cpclass(m->cls, e->type); if (!k) { vm.exc = 0; continue; } if (!subclass(x->cls, k)) continue; } h = i; break; }
      if (h >= 0) { R[m->excreg].a = x; pc = m->ins + m->ht[h]; goto backedge; }
      if (m->flags & ACC_SYNC) slowop(R, &(Ins){ SYNCOUT });
      if (m->isclinit) { m->cls->state = C_ERROR; if (!subclass(x->cls, load("java/lang/Error"))) { vm.R = R; FPC(R) = pc; Obj *c = x; throwc("java/lang/ExceptionInInitializerError", 0); x = vm.exc; vm.exc = 0; Field *f = findf(x->cls, sym("cause", -1), 0); FLD(x, f->off, Obj *) = c; } }
      R = FPREV(R); pc = FPC(R);
    } }

  resched: {
    vm.resched = 0; int alive = 0; for (Thread *t = vm.threads; t; t = t->next) alive |= t->state != T_DEAD && !t->daemon;
    if (!alive) return 0;
    Thread *t = pick(); if (!t) { out_flush(); return idle_ms < 0 ? -2 : idle_ms; }
    vm.cur = t; vm.limit = t->limit; vm.budget = SLICE; R = t->R; m = FM(R); pc = FPC(R);
    if (UNLIKELY(t->exc != 0)) { vm.exc = t->exc; t->exc = 0; pc = FPC(R) = pc - 1; goto throw_; }
    if (slice_ms && now_ns() > slice_end) return -1;
    NEXT; }
}

int needinit(Class *k, Method **T) {                  // 1 : exécuter *T d'abord ; 0 : continuer (ou bloqué / exception)
  if (k->state == C_DONE) return 0;
  if (k->state == C_RUNNING) { if (k->initby != vm.cur) vm.budget = 0, vm.resched = 1; return 0; }
  if (k->state == C_ERROR) { vm.R = vm.R; throwc("java/lang/NoClassDefFoundError", "Could not initialize class %s", cname(k)); return 0; }
  if (k->super && needinit(k->super, T)) return 1; if (vm.exc || vm.resched) return 0;
  Method *m = 0; for (int i = 0; i < k->nm; i++) if (k->methods[i].isclinit) m = &k->methods[i];
  if (!m) { k->state = C_DONE; return 0; }
  k->state = C_RUNNING; k->initby = vm.cur; *T = m; return 1; }

int vm_boot(const char *mainc, int argc, char **argv) {
  jit_init(); vm.Object = load("java/lang/Object"); vm.String = load("java/lang/String"); vm.oval = findf(vm.String, sym("value", -1), 0)->off;
  vm.ClassC = load("java/lang/Class"); vm.ocptr = findf(vm.ClassC, sym("ptr", -1), 0)->off; vm.Throwable = load("java/lang/Throwable"); vm.omsg = findf(vm.Throwable, sym("message", -1), 0)->off; vm.otrace = findf(vm.Throwable, sym("trace", -1), 0)->off;
  vm.Thread_ = load("java/lang/Thread"); vm.otptr = findf(vm.Thread_, sym("ptr", -1), 0)->off; unwind_base_init();
  char b[1024]; snprintf(b, sizeof b, "%s", mainc); for (char *p = b; *p; p++) if (*p == '.') *p = '/';
  vm.R = 0; Class *k = load(b); if (!k) { fprintf(stderr, "Erreur : classe %s introuvable\n", mainc); return 1; }
  Method *m = findm(k, sym("main", -1), sym("([Ljava/lang/String;)V", -1)); if (!m || !(m->flags & ACC_STATIC)) { fprintf(stderr, "Erreur : pas de main(String[]) statique dans %s\n", mainc); return 1; }
  Thread *t = newthread(0); base_main[0].m = m; Obj *o = alloc(vm.Thread_, vm.Thread_->isize); FLD(o, vm.otptr, i64) = (i64)(uintptr_t)t; FLD(o, findf(vm.Thread_, sym("name", -1), 0)->off, Obj *) = intern(newstr("main")); FLD(o, findf(vm.Thread_, sym("started", -1), 0)->off, u8) = 1; t->obj = o;
  Obj *a = newarr(arrayof(vm.String), argc); for (int i = 0; i < argc; i++) ARR(a, Obj *)[i] = newstr(argv[i]); t->R[0].a = a; return 0; }
