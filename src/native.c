// Méthodes natives : le strict minimum, le reste de la bibliothèque est en Java (lib/).
#include "jvm.h"
static char ob[1 << 16]; static int on;
#ifdef __wasm__
__attribute__((import_module("env"), import_name("out"))) void js_out(int fd, const char *, int);
void out_flush(void) { if (on) js_out(1, ob, on); on = 0; }
void out_write(int fd, const char *p, int n) { if (fd == 2) { out_flush(); js_out(2, p, n); return; } if (on + n > (int)sizeof ob) out_flush(); if (n > (int)sizeof ob) { js_out(1, p, n); return; } memcpy(ob + on, p, n); on += n; }
#else
void out_flush(void) { if (on) fwrite(ob, 1, on, stdout); on = 0; fflush(stdout); }
void out_write(int fd, const char *p, int n) { if (fd == 2) { out_flush(); fwrite(p, 1, n, stderr); return; } if (on + n > (int)sizeof ob) out_flush(); if (n > (int)sizeof ob) { fwrite(p, 1, n, stdout); return; } memcpy(ob + on, p, n); on += n; }
#endif
i64 now_ns(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000000000ll + t.tv_nsec; }

// Plus court décimal qui redonne le même nombre, au format Java
static int digits(double d, int isf, char *dg, int *ex) { // chiffres significatifs et exposant décimal, d > 0
  char b[40]; int lo = isf ? d < 1.2e-38 ? 2 : 6 : d < 2.3e-308 ? 2 : 15, hi = isf ? 9 : 17; // sous-normaux : moins de chiffres suffisent
  for (int p = lo; p <= hi; p++) { snprintf(b, sizeof b, "%.*e", p - 1, d); if (isf ? strtof(b, 0) == (float)d : strtod(b, 0) == d) break; }
  int n = 0; char *q = b; for (; *q != 'e'; q++) if (*q != '.') dg[n++] = *q; *ex = atoi(q + 1); while (n > 1 && dg[n - 1] == '0') n--; dg[n] = 0; return n; }
int fmt_double(char *o, double d, int isf) {
  char *s = o; if (d != d) return sprintf(o, "NaN"); if (signbit(d)) { *s++ = '-'; d = -d; } if (isinf(d)) return s - o + sprintf(s, "Infinity"); if (d == 0) return s - o + sprintf(s, "0.0");
  char dg[40]; int e, n = digits(d, isf, dg, &e), i;
  if (e >= -3 && e < 7) { if (e < 0) { *s++ = '0'; *s++ = '.'; for (i = -1; i > e; i--) *s++ = '0'; for (i = 0; i < n; i++) *s++ = dg[i]; }
    else { for (i = 0; i <= e; i++) *s++ = i < n ? dg[i] : '0'; *s++ = '.'; if (n > e + 1) for (; i < n; i++) *s++ = dg[i]; else *s++ = '0'; } *s = 0; return s - o; }
  *s++ = dg[0]; *s++ = '.'; if (n == 1) *s++ = '0'; for (i = 1; i < n; i++) *s++ = dg[i]; return s - o + sprintf(s, "E%d", e); }
static int fmt_fixed(char *o, double d, int prec) {  // %.nf : arrondi HALF_UP sur les chiffres décimaux, comme Java
  char *s = o; if (signbit(d)) { *s++ = '-'; d = -d; } char dg[400]; int e = 0, n = d == 0 ? (dg[0] = '0', 1) : digits(d, 0, dg, &e); int keep = e + 1 + prec, up = 0;
  if (keep < n) { up = keep >= 0 && dg[keep] >= '5'; n = keep < 0 ? 0 : keep; for (int i = n - 1; up && i >= 0; i--) { if (dg[i] == '9') dg[i] = '0'; else { dg[i]++; up = 0; } } if (up) { memmove(dg + 1, dg, n); dg[0] = '1'; n++; e++; } }
  if (e < 0) *s++ = '0'; for (int i = 0; i <= e; i++) *s++ = i < n ? dg[i] : '0'; if (prec) *s++ = '.'; for (int i = 1; i <= prec; i++) { int k = e + i; *s++ = k >= 0 && k < n ? dg[k] : '0'; } *s = 0; return s - o; }
static int itoa_(char *o, i64 v) { char t[24]; int n = 0, k = 0; u64 u = v < 0 ? -(u64)v : v; do t[n++] = '0' + u % 10; while (u /= 10); if (v < 0) o[k++] = '-'; while (n) o[k++] = t[--n]; return k; }

typedef struct { const char *recipe; const char *desc; Obj **cst; } Concat;
void concat(Val *R, Ins *pc) {
  static u16 *b; static int cap; int n = 0; Concat *x = pc->p; u16 *as = (u16 *)(pc + 1); const char *d = x->desc + 1; int nc = 0;
  #define ROOM(k) if (n + (k) > cap) { cap = (n + (k)) * 2 + 256; b = realloc(b, cap * 2); }
  for (const u8 *r = (const u8 *)x->recipe; *r; r++) { char t = 0, q[64]; int l = 0; Obj *s = 0;
    if (*r == 1) { d = dtype(d, &t); Val v = R[*as]; as += t == 'J' || t == 'D' ? 2 : 1;
      switch (t) { case 'A': s = v.a; if (!s) l = sprintf(q, "null"); break; case 'Z': l = sprintf(q, v.i ? "true" : "false"); break; case 'C': ROOM(1) b[n++] = v.i; continue;
        case 'J': l = itoa_(q, v.j); break; case 'F': l = fmt_double(q, v.f, 1); break; case 'D': l = fmt_double(q, v.d, 0); break; default: l = itoa_(q, v.i); } }
    else if (*r == 2) s = x->cst[nc++];
    else { u32 c = *r; if (c >= 0xE0) { c = (c & 15) << 12 | (r[1] & 63) << 6 | (r[2] & 63); r += 2; } else if (c >= 0xC0) { c = (c & 31) << 6 | (r[1] & 63); r++; } ROOM(1) b[n++] = c; continue; }
    if (s) { Obj *v = FLD(s, vm.oval, Obj *); ROOM((int)v->len) memcpy(b + n, ARR(v, u16), v->len * 2); n += v->len; } else { ROOM(l) for (int i = 0; i < l; i++) b[n++] = q[i]; } }
  R[pc->a].a = newstrn(b, n); }

static Class *kof(Obj *o) { return (Class *)(uintptr_t)FLD(o, vm.ocptr, i64); }
static Obj *str(const char *b) { return newstr(b); }
static Val VA(Obj *o) { Val v; v.u = 0; v.a = o; return v; } static Val VI(i32 i) { Val v; v.u = 0; v.i = i; return v; } static Val VJ(i64 j) { Val v; v.j = j; return v; } static Val VD(double d) { Val v; v.d = d; return v; } static Val VF(float f) { Val v; v.u = 0; v.f = f; return v; }
#define N(n) static Val n(Val *a)
#define NPE() do { throwc("java/lang/NullPointerException", 0); return VI(0); } while (0)
static char *dots(char *s) { for (char *p = s; *p; p++) if (*p == '/') *p = '.'; return s; }

N(o_getClass) { return VA(mirror(a[0].a->cls)); }
N(o_hash) { u64 p = (uintptr_t)a[0].a >> 4; return VI((i32)((p * 0x9E3779B97F4A7C15ull) >> 34)); }
N(o_clone) { Obj *o = a[0].a; Class *k = o->cls; u32 z = k->elem ? DATA + (o->len << k->eshift) : k->isize; Obj *c = alloc(k, z); if (!c) { throwc("java/lang/OutOfMemoryError", 0); return VI(0); } memcpy((u8 *)c + HDR, (u8 *)o + HDR, z - HDR); return VA(c); }
static void wake(Obj *o, int all) { for (Thread *t = vm.threads; t; t = t->next) if (t->state == T_WAITING && t->wobj == o) { t->state = T_RELOCK; if (!all) return; } }
N(o_notify) { if (a[0].a->lw >> 20 != vm.cur->id) throwc("java/lang/IllegalMonitorStateException", "current thread is not owner"); else wake(a[0].a, 0); return VI(0); }
N(o_notifyAll) { if (a[0].a->lw >> 20 != vm.cur->id) throwc("java/lang/IllegalMonitorStateException", "current thread is not owner"); else wake(a[0].a, 1); return VI(0); }
static int intr(void) { if (!vm.cur->intr) return 0; vm.cur->intr = 0; throwc("java/lang/InterruptedException", 0); return 1; }
N(o_wait) { Obj *o = a[0].a; Thread *t = vm.cur; if (o->lw >> 20 != t->id) { throwc("java/lang/IllegalMonitorStateException", "current thread is not owner"); return VI(0); } if (intr()) return VI(0);
  t->cnt = o->lw & 0xFFFFC; o->lw &= 1; t->state = T_WAITING; t->wobj = o; t->wake = a[1].j ? now_ns() + a[1].j * 1000000 : 0; vm.resched = 1; return VI(0); }
N(t_start) { Thread *t = newthread(a[0].a); if (t) t->daemon = a[1].i; return VI(0); }
N(t_cur) { return VA(vm.cur->obj); }
static Thread *thr(Obj *o) { for (Thread *t = vm.threads; t; t = t->next) if (t->obj == o && t->state != T_DEAD) return t; return 0; }
N(t_alive) { return VI(thr(a[0].a) != 0); }
N(t_sleep) { if (intr()) return VI(0); vm.cur->state = T_SLEEP; vm.cur->wake = now_ns() + a[0].j * 1000000; vm.resched = 1; return VI(0); }
N(t_yield) { vm.resched = 1; return VI(0); }
N(t_holds) { return VI(a[0].a->lw >> 20 == vm.cur->id); }
N(t_state) { Thread *t = thr(a[0].a); return VI(!t ? 5 : t->state == T_RUN ? 1 : t->state == T_BLOCKED || t->state == T_RELOCK ? 2 : t->wake ? 4 : 3); }
N(t_isintr) { Thread *t = thr(a[0].a); return VI(t && t->intr); }
N(t_interrupted) { int r = vm.cur->intr; vm.cur->intr = 0; return VI(r); }
N(t_interrupt) { Thread *t = thr(a[0].a); if (!t) return VI(0); if (t->state == T_SLEEP || t->state == T_WAITING) { t->state = t->state == T_SLEEP ? T_RUN : T_RELOCK; t->wake = 0; Obj *s = vm.exc; throwc("java/lang/InterruptedException", t->wobj ? 0 : "sleep interrupted"); t->exc = vm.exc; vm.exc = s; } else t->intr = 1; return VI(0); }

N(s_arraycopy) { Obj *s = a[0].a, *d = a[2].a; i32 sp = a[1].i, dp = a[3].i, n = a[4].i; if (!s || !d) NPE();
  if (!s->cls->elem || !d->cls->elem || s->cls->etype != d->cls->etype) { throwc("java/lang/ArrayStoreException", 0); return VI(0); }
  if (sp < 0 || dp < 0 || n < 0 || (u32)sp + (u32)n > s->len || (u32)dp + (u32)n > d->len) { throwc("java/lang/ArrayIndexOutOfBoundsException", "arraycopy: length %d out of bounds", n); return VI(0); }
  int h = s->cls->eshift; if (!s->cls->etype && !subclass(s->cls, d->cls)) { for (int i = 0; i < n; i++) { Obj *o = ARR(s, Obj *)[sp + i]; if (o && !subclass(o->cls, d->cls->elem)) { throwc("java/lang/ArrayStoreException", 0); return VI(0); } ARR(d, Obj *)[dp + i] = o; } return VI(0); }
  memmove(ARR(d, u8) + ((size_t)dp << h), ARR(s, u8) + ((size_t)sp << h), (size_t)n << h); return VI(0); }
N(s_nano) { return VJ(now_ns()); }
N(s_millis) { struct timespec t; clock_gettime(CLOCK_REALTIME, &t); return VJ(t.tv_sec * 1000ll + t.tv_nsec / 1000000); }
N(s_exit) { out_flush(); exit(a[0].i); }
N(s_gc) { vm.gcbytes = ~0ull; return VI(0); }
extern u64 heap_used(void);
N(s_gcs) { return VI(vm.gcs); }
N(p_write) { Obj *v = FLD(a[1].a, vm.oval, Obj *); u16 *c = ARR(v, u16); char q[512]; int n = v->len; // ASCII court : pas d'allocation
  if (n < 512) { int i = 0; for (; i < n && c[i] < 128; i++) q[i] = c[i]; if (i == n) { out_write(a[0].i, q, n); return VI(0); } }
  char *s = cstr(a[1].a); out_write(a[0].i, s, strlen(s)); free(s); return VI(0); }
N(p_flush) { out_flush(); return VI(0); }
N(str_intern) { return VA(intern(a[0].a)); }
N(str_eq) { Obj *x = FLD(a[0].a, vm.oval, Obj *), *y; if (a[0].a == a[1].a) return VI(1); if (!a[1].a || a[1].a->cls != vm.String) return VI(0); y = FLD(a[1].a, vm.oval, Obj *); return VI(x->len == y->len && !memcmp(ARR(x, u16), ARR(y, u16), x->len * 2)); }
N(i_str) { char b[32]; b[itoa_(b, a[0].i)] = 0; return VA(str(b)); }
N(l_str) { char b[32]; b[itoa_(b, a[0].j)] = 0; return VA(str(b)); }
N(d_str) { char b[64]; fmt_double(b, a[0].d, 0); return VA(str(b)); }
N(f_str) { char b[64]; fmt_double(b, a[0].f, 1); return VA(str(b)); }
N(d_fixed) { char b[800]; int p = a[2].i; fmt_fixed(b, a[0].d, p > 340 ? 340 : p); return VA(str(b)); }
N(d_parse) { if (!a[0].a) NPE(); char *s = cstr(a[0].a), *e, *q = s; while (*q == ' ') q++; Val r = VD(strtod(q, &e)); if (e != q && strchr("dDfF", *e) && *e) e++; while (*e == ' ') e++; if (e == q || *e || strpbrk(q, "xX")) throwc("java/lang/NumberFormatException", *q ? "For input string: \"%s\"" : "empty String", s); free(s); return r; }
N(same) { return a[0]; }
N(nan_d) { if (a[0].d != a[0].d) a[0].u = 0x7ff8000000000000ull; return a[0]; }
N(f_bits) { return VI(a[0].f != a[0].f ? 0x7fc00000 : a[0].i); }
N(f_frombits) { return VF(a[0].f); }
#define M1(n) N(m_##n) { return VD(n(a[0].d)); }
M1(sin) M1(cos) M1(tan) M1(asin) M1(acos) M1(atan) M1(exp) M1(log) M1(log10) M1(sqrt)  M1(floor) M1(ceil) M1(rint) M1(sinh) M1(cosh) M1(tanh) M1(log1p) M1(expm1)
N(m_cbrt) {
#ifdef __wasm__
  return VD(cbrt(a[0].d));
#else
  return VD((double)cbrtl(a[0].d)); // cbrt de glibc : 1 ulp d'erreur
#endif
}
N(m_pow) { double x = a[0].d, y = a[2].d; if (y != y || (fabs(x) == 1 && isinf(y))) return VD(NAN); return VD(y == 2 ? x * x : pow(x, y)); }
N(m_atan2) { return VD(atan2(a[0].d, a[2].d)); }
N(m_hypot) { return VD(hypot(a[0].d, a[2].d)); }

N(c_name) { Class *k = kof(a[0].a); char b[1024]; snprintf(b, sizeof b, "%s", k->name); return VA(str(dots(b))); }
N(c_simple) { Class *k = kof(a[0].a); int dim = 0; while (k->elem) k = k->elem, dim++; const char *n = k->name; char b[1024];
  if (k->etype) { static const char *P[] = { "byte","char","short","int","long","float","double" }; n = k->etype == 'Z' ? "boolean" : P[tsuf(k->etype)]; }
  for (const char *p = n; *p; p++) if (*p == '/' || (*p == '$' && p[1] && strncmp(p, "$$Lambda", 8))) n = p + 1; 
  if (!k->etype && !strstr(k->name, "$$Lambda")) while (*n >= '0' && *n <= '9') n++;
  snprintf(b, sizeof b, "%s", n); while (dim--) strcat(b, "[]"); return VA(str(b)); }
N(c_isinst) { return VI(a[1].a && subclass(a[1].a->cls, kof(a[0].a))); }
N(c_super) { Class *s = kof(a[0].a)->super; return VA(s ? mirror(s) : 0); }
N(c_isiface) { return VI((kof(a[0].a)->flags & ACC_INTERFACE) != 0); }
N(c_isarray) { return VI(kof(a[0].a)->elem != 0); }
N(c_comp) { Class *s = kof(a[0].a)->elem; return VA(s ? mirror(s) : 0); }
N(c_enumv) { Field *f = findf(kof(a[0].a), sym("$VALUES", -1), 0); return VA(f ? f->sv.a : 0); }
N(c_newarr) { Class *k = kof(a[0].a); Obj *o = newarr(k->etype ? k->arr : arrayof(k), a[1].i); return VA(o); }

typedef struct { Method *m; i32 pc; i32 pad; } TE;
void fill_trace(Obj *ex) {                           // tableau long[] de (méthode, pc)
  int n = 0; for (Val *f = vm.R; f && n < 1024; f = FPREV(f)) n++; Obj *t = newarr(load("[J"), n * 2); if (!t) return; int k = 0, skip = 1; i64 *e = ARR(t, i64);
  for (Val *f = vm.R; f && k < n; f = FPREV(f)) { Method *m = FM(f); if (!m->bpc) continue; if (skip && !strcmp(m->name, "<init>") && subclass(m->cls, vm.Throwable)) continue; if (skip && m->cls == vm.Throwable) continue; skip = 0;
    e[2 * k] = (i64)(uintptr_t)m; e[2 * k++ + 1] = m->bpc[FPC(f) - m->ins]; }
  FLD(ex, vm.otrace, Obj *) = t; }
N(th_fill) { fill_trace(a[0].a); return a[0]; }
N(th_trace) { Obj *t = FLD(a[0].a, vm.otrace, Obj *); if (!t) return VA(str("")); i64 *e = ARR(t, i64); u32 n = t->len / 2; char *b = malloc(n * 700 + 1), *q = b; *q = 0;
  for (u32 i = 0; i < n && e[2 * i]; i++) { Method *m = (Method *)(uintptr_t)e[2 * i]; int pc = e[2 * i + 1], ln = 0, best = -1; if (strstr(m->cls->name, "$$Lambda")) continue;
    for (int j = 0; j < m->nlines; j++) { int s = U2(m->lines + 4 * j), l = U2(m->lines + 4 * j + 2); if (s <= pc && s > best) best = s, ln = l; }
    char c[512]; snprintf(c, sizeof c, "%s", m->cls->name); q += sprintf(q, "\tat %s.%.80s", dots(c), m->name); q += ln ? sprintf(q, "(%.80s:%d)\n", m->cls->src ? m->cls->src : "?", ln) : sprintf(q, "(mjvm)\n"); }
  Obj *s = str(b); free(b); return VA(s); }

static Obj *boxv(char t, Val v) { static const char *K[] = { "Byte","Character","Short","Integer","Long","Float","Double" }; char b[64]; snprintf(b, sizeof b, "java/lang/%s", t == 'Z' ? "Boolean" : K[tsuf(t)]); Class *k = load(b); Obj *o = alloc(k, k->isize); u32 f = findf(k, sym("value", -1), 0)->off;
  switch (tsize(t)) { case 1: FLD(o, f, u8) = v.i; break; case 2: FLD(o, f, u16) = v.i; break; case 4: FLD(o, f, i32) = v.i; break; default: FLD(o, f, i64) = v.j; } return o; }
N(r_vals) { Class *k = a[0].a->cls; int n = 0; for (int i = 0; i < k->nf; i++) n += !(k->fields[i].flags & ACC_STATIC); Obj *r = newarr(arrayof(vm.Object), n); n = 0;
  for (int i = 0; i < k->nf; i++) { Field *f = &k->fields[i]; if (f->flags & ACC_STATIC) continue; Val v; v.u = 0; char t = *f->desc; Obj *o = a[0].a;
    switch (tsuf(t)) { case 0: v.i = FLD(o, f->off, i8); break; case 1: v.i = FLD(o, f->off, u16); break; case 2: v.i = FLD(o, f->off, i16); break; case 3: case 5: v.i = FLD(o, f->off, i32); break; case 4: case 6: v.j = FLD(o, f->off, i64); break; default: v.a = FLD(o, f->off, Obj *); }
    ARR(r, Obj *)[n++] = tsuf(t) == 7 ? v.a : boxv(t, v); } return VA(r); }
N(r_names) { Class *k = a[0].a->cls; int n = 0; for (int i = 0; i < k->nf; i++) n += !(k->fields[i].flags & ACC_STATIC); Obj *r = newarr(arrayof(vm.String), n); n = 0; for (int i = 0; i < k->nf; i++) if (!(k->fields[i].flags & ACC_STATIC)) ARR(r, Obj *)[n++] = newstr(k->fields[i].name); return VA(r); }
N(sb_appd) { char b[64]; int l = fmt_double(b, a[2].d, a[4].i); Obj *v = a[0].a; for (int i = 0; i < l; i++) ARR(v, u16)[a[1].i + i] = b[i]; return VI(l); }

// ---- Fichiers et sockets. Retours : -1 erreur/fin, -2 à réessayer (socket non bloquante)
#ifdef __wasm__
#define NOIO(n, r) N(n) { return VI(r); }
NOIO(io_open, -1) NOIO(io_close, 0) NOIO(io_del, 0) NOIO(io_mkdir, 0) NOIO(io_list, 0) NOIO(io_ren, 0) NOIO(io_listen, -1) NOIO(io_accept, -1) NOIO(io_conn, -1) NOIO(io_port, 0)
N(io_stat) { return VJ(-1); }
N(io_read) { return VI(-1); }
N(io_write) { if (a[0].i > 2) return VI(-1); out_write(a[0].i, ARR(a[1].a, char) + a[2].i, a[3].i); return VI(a[3].i); }
#else
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <dirent.h>
#include <signal.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <netdb.h>
N(io_open) { static const int F[] = { O_RDONLY, O_WRONLY | O_CREAT | O_TRUNC, O_WRONLY | O_CREAT | O_APPEND, O_WRONLY | O_CREAT | O_EXCL }; char *s = cstr(a[0].a); struct stat t; int fd = open(s, F[a[1].i & 3] | O_CLOEXEC, 0666); if (fd >= 0 && !fstat(fd, &t) && S_ISDIR(t.st_mode)) { close(fd); fd = -1; } free(s); return VI(fd); }
N(io_close) { if (a[0].i > 2) close(a[0].i); return VI(0); }
N(io_read) { Obj *b = a[1].a; int fd = a[0].i; if (!fd) out_flush(); ssize_t r = read(fd, ARR(b, u8) + a[2].i, a[3].i); return VI(r > 0 ? r : r < 0 && (errno == EAGAIN || errno == EINTR) ? -2 : -1); }
N(io_write) { int fd = a[0].i; char *p = ARR(a[1].a, char) + a[2].i; if (fd <= 2) { out_write(fd, p, a[3].i); return VI(a[3].i); } ssize_t r = write(fd, p, a[3].i); return VI(r >= 0 ? r : errno == EAGAIN || errno == EINTR ? -2 : -1); }
N(io_stat) { char *s = cstr(a[0].a); struct stat t; int r = stat(s, &t); free(s); if (r) return VJ(-1); switch (a[1].i) { case 0: return VJ(t.st_size); case 1: return VJ(S_ISDIR(t.st_mode) ? 1 : 0); default: return VJ(t.st_mtime * 1000ll); } }
N(io_del) { char *s = cstr(a[0].a); int r = remove(s); free(s); return VI(!r); }
N(io_mkdir) { char *s = cstr(a[0].a); int r = mkdir(s, 0777); free(s); return VI(!r); }
N(io_ren) { char *s = cstr(a[0].a), *d = cstr(a[1].a); int r = rename(s, d); free(s); free(d); return VI(!r); }
N(io_list) { char *s = cstr(a[0].a); DIR *d = opendir(s); free(s); if (!d) return VA(0); char **v = 0; int n = 0; struct dirent *e; while ((e = readdir(d))) if (strcmp(e->d_name, ".") && strcmp(e->d_name, "..")) { v = realloc(v, (n + 1) * sizeof *v); v[n++] = strdup(e->d_name); } closedir(d);
  Obj *r = newarr(arrayof(vm.String), n); for (int i = 0; i < n; i++) { ARR(r, Obj *)[i] = newstr(v[i]); free(v[i]); } free(v); return VA(r); }
static int nonblock(int fd) { int one = 1; fcntl(fd, F_SETFL, O_NONBLOCK); setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one); return fd; }
N(io_listen) { signal(SIGPIPE, SIG_IGN); int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0), one = 1; struct sockaddr_in s = { .sin_family = AF_INET, .sin_port = htons(a[0].i), .sin_addr.s_addr = htonl(a[1].i ? INADDR_LOOPBACK : INADDR_ANY) }; setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one); if (bind(fd, (void *)&s, sizeof s) || listen(fd, 128)) { close(fd); return VI(-1); } return VI(nonblock(fd)); }
N(io_accept) { int fd = accept(a[0].i, 0, 0); return VI(fd >= 0 ? nonblock(fd) : errno == EAGAIN || errno == EINTR || errno == ECONNABORTED ? -2 : -1); }
N(io_port) { struct sockaddr_in s; socklen_t l = sizeof s; return VI(getsockname(a[0].i, (void *)&s, &l) ? 0 : ntohs(s.sin_port)); }
N(io_conn) { signal(SIGPIPE, SIG_IGN); char *h = cstr(a[0].a), p[8]; snprintf(p, 8, "%d", a[1].i & 65535); struct addrinfo q = { .ai_family = AF_INET, .ai_socktype = SOCK_STREAM }, *r = 0; int fd = -1; if (!getaddrinfo(h, p, &q, &r)) { fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0); if (connect(fd, r->ai_addr, r->ai_addrlen)) { close(fd); fd = -1; } freeaddrinfo(r); } else fd = -3; free(h); return VI(fd < 0 ? fd : nonblock(fd)); }
#endif
N(c_res) { char *s = cstr(a[0].a); u32 n; const u8 *b = findres(s, 0, &n); free(s); if (!b) return VA(0); Obj *o = newarr(load("[B"), n); if (o) memcpy(ARR(o, u8), b, n); return VA(o); }

static const struct { const char *c, *n; Native f; } T[] = {
#define IO(n, f) {"java/io/FileIO", n, f}
  IO("open", io_open), IO("close", io_close), IO("read", io_read), IO("write", io_write), IO("stat", io_stat), IO("delete", io_del), IO("mkdir", io_mkdir), IO("rename", io_ren), IO("list", io_list), IO("listen", io_listen), IO("accept", io_accept), IO("connect", io_conn), IO("port", io_port), {"java/lang/Class", "res0", c_res},
#define C(c) "java/lang/" c
  {C("Object"),"getClass",o_getClass},{C("Object"),"hashCode",o_hash},{C("Object"),"clone",o_clone},{C("Object"),"notify",o_notify},{C("Object"),"notifyAll",o_notifyAll},{C("Object"),"wait0",o_wait},
  {C("Thread"),"start0",t_start},{C("Thread"),"currentThread",t_cur},{C("Thread"),"isAlive",t_alive},{C("Thread"),"sleep0",t_sleep},{C("Thread"),"yield",t_yield},{C("Thread"),"holdsLock",t_holds},{C("Thread"),"interrupt",t_interrupt},{C("Thread"),"isInterrupted",t_isintr},{C("Thread"),"interrupted",t_interrupted},{C("Thread"),"state0",t_state},
  {C("System"),"arraycopy",s_arraycopy},{C("System"),"nanoTime",s_nano},{C("System"),"currentTimeMillis",s_millis},{C("System"),"exit",s_exit},{C("System"),"gc",s_gc},{C("System"),"identityHashCode0",o_hash},{C("System"),"gcCount",s_gcs},
  {"java/io/PrintStream","write0",p_write},{"java/io/PrintStream","flush0",p_flush},
  {C("String"),"intern",str_intern},{C("String"),"equals",str_eq},{C("Integer"),"toString",i_str},{C("Long"),"toString",l_str},{C("Double"),"toString",d_str},{C("Float"),"toString",f_str},{C("Double"),"fixed",d_fixed},{C("Double"),"parseDouble",d_parse},
  {C("Double"),"doubleToRawLongBits",same},{C("Double"),"doubleToLongBits",nan_d},{C("Double"),"longBitsToDouble",same},{C("Float"),"floatToIntBits",f_bits},{C("Float"),"floatToRawIntBits",f_bits},{C("Float"),"intBitsToFloat",f_frombits},{C("StringBuilder"),"putd",sb_appd},
#define F(n) {C("Math"),#n,m_##n}
  F(sin),F(cos),F(tan),F(asin),F(acos),F(atan),F(exp),F(log),F(log10),F(sqrt),F(cbrt),F(floor),F(ceil),F(rint),F(sinh),F(cosh),F(tanh),F(log1p),F(expm1),F(pow),F(atan2),F(hypot),
  {C("Class"),"getName",c_name},{C("Class"),"getSimpleName",c_simple},{C("Class"),"isInstance",c_isinst},{C("Class"),"getSuperclass",c_super},{C("Class"),"isInterface",c_isiface},{C("Class"),"isArray",c_isarray},{C("Class"),"getComponentType",c_comp},{C("Class"),"getEnumConstants",c_enumv},{C("Class"),"newArray",c_newarr},
  {C("Throwable"),"fillInStackTrace",th_fill},{C("Throwable"),"trace0",th_trace},{C("Record"),"vals",r_vals},{C("Record"),"names",r_names},
};
Native find_native(const char *c, const char *n) { for (u32 i = 0; i < sizeof T / sizeof *T; i++) if (!strcmp(T[i].n, n) && !strcmp(T[i].c, c)) return T[i].f; return 0; }
