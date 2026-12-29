// Tas : blocs de 64 Ko par classe de taille, allocation "bump", marquage puis balayage paresseux.
#include "jvm.h"
#if defined(__linux__)
#include <sys/mman.h>
#endif
#define BLK 65536u
#define MAXSMALL 32768u
enum { B_FREE, B_SMALL, B_LARGE, B_CONT };
typedef struct { u32 size, live; u8 kind, sc, swept; } Blk;   // size : octets (petit) ou nb de blocs (grand)
static u8 *heap; static Blk *blk; static u32 nmax, hiwater, rover;
static u32 csz[NSC]; static u8 scof[MAXSMALL / 16 + 1]; static int nsc;
static u32 sweeppos[NSC];
static Obj **stk; static size_t sn, scap; static u64 livebytes;
static Obj **roots; static int nroots;
#ifndef MINGC
#define MINGC (24u << 20)   // seuil minimal entre deux GC
#endif

void addroot(Obj *o) { if (!(nroots & (nroots + 1))) roots = realloc(roots, (nroots + 1) * 2 * sizeof *roots); roots[nroots++] = o; }

void heap_init(u64 max) {
  nmax = max / BLK;
#if defined(__linux__)
  heap = mmap(0, (u64)(nmax + 1) * BLK, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
  if (heap == MAP_FAILED) { fputs("mjvm: impossible de réserver le tas\n", stderr); exit(1); }
#else
  heap = malloc((size_t)(nmax + 1) * BLK); if (!heap) { fputs("mjvm: impossible de réserver le tas\n", stderr); exit(1); }
#endif
  heap = (u8 *)(((uintptr_t)heap + BLK - 1) & ~(uintptr_t)(BLK - 1));
  blk = xalloc(nmax * sizeof(Blk));
  for (u32 s = 16; s <= 512; s += 16) csz[nsc++] = s;
  for (u32 n = 100; n >= 2; n--) { u32 s = BLK / n & ~15u; if (s > csz[nsc - 1] * 9 / 8 && s <= MAXSMALL) csz[nsc++] = s; }
  for (u32 i = 0, c = 0; i <= MAXSMALL / 16; i++) { while (csz[c] < i * 16) c++; scof[i] = c; }
  vm.gclimit = MINGC;
}
int sizeclass(u32 sz, u32 *rsz) { int c = scof[(sz + 15) / 16]; *rsz = csz[c]; return c; }

static i32 getblocks(u32 n) {                       // n blocs libres contigus
  for (int pass = 0; pass < 2; pass++) {
    for (u32 i = pass ? 0 : rover, k = 0; i < nmax; i++) {
      k = blk[i].kind == B_FREE ? k + 1 : 0;
      if (k == n) {
        u32 s = i + 1 - n; rover = i + 1;
        if (s < hiwater) memset(heap + (u64)s * BLK, 0, (u64)((i + 1 < hiwater ? i + 1 : hiwater) - s) * BLK);
        if (i + 1 > hiwater) hiwater = i + 1;
        return s;
      }
    }
  }
  return -1;
}
#define LIVE(o) ((o)->cls && ((o)->lw & 1) == vm.epoch)
static int nextrun(int c) {                         // prochaine plage libre de la classe c
  Run *r = &vm.run[c]; u32 sz = csz[c];
  for (;;) {
    u8 *p = r->end;
    while (p < r->bend && LIVE((Obj *)p)) p += sz;
    if (p < r->bend) {
      u8 *q = p; while (q < r->bend && !LIVE((Obj *)q)) q += sz;
      memset(p, 0, q - p); r->cur = p; r->end = q; vm.gcbytes += q - p; return 1;
    }
    u32 i = sweeppos[c];
    while (i < hiwater && !(blk[i].kind == B_SMALL && blk[i].sc == c && !blk[i].swept)) i++;
    sweeppos[c] = i;
    if (i < hiwater) { blk[i].swept = 1; r->cur = r->end = heap + (u64)i * BLK; r->bend = r->end + BLK / sz * sz; continue; }
    i32 b = getblocks(1); if (b < 0) return 0;
    blk[b] = (Blk){ sz, 0, B_SMALL, c, 1 };
    r->cur = heap + (u64)b * BLK; r->end = r->bend = r->cur + BLK / sz * sz; vm.gcbytes += BLK; return 1;
  }
}
Obj *alloc(Class *k, u32 sz) {                      // ne déclenche jamais de GC : seul l'interpréteur le fait
  Obj *o;
  if (LIKELY(sz <= MAXSMALL)) {
    int c = scof[(sz + 15) / 16]; Run *r = &vm.run[c];
    if (UNLIKELY(r->cur >= r->end) && !nextrun(c)) return 0;
    o = (Obj *)r->cur; r->cur += csz[c];
  } else {
    u32 n = ((u64)sz + BLK - 1) / BLK; i32 b = getblocks(n); if (b < 0) return 0;
    blk[b] = (Blk){ n, 0, B_LARGE, 0, 1 }; for (u32 i = 1; i < n; i++) blk[b + i].kind = B_CONT;
    o = (Obj *)(heap + (u64)b * BLK); vm.gcbytes += (u64)n * BLK;
  }
  o->cls = k; o->lw = vm.epoch; return o;
}
Obj *newarr(Class *a, i32 n) {
  u64 sz = DATA + ((u64)(u32)n << a->eshift);
  Obj *o = sz > 0xF0000000u ? 0 : alloc(a, sz); if (o) o->len = n; return o;
}
static inline void mark(Obj *o) {
  if (!o || (o->lw & 1) == vm.epoch) return;
  o->lw ^= 1; Blk *b = &blk[((u8 *)o - heap) / BLK]; b->live++; livebytes += b->kind == B_SMALL ? b->size : b->size * BLK;
  if (!o->cls->kind) return;
  if (sn == scap) { scap = scap ? scap * 2 : 4096; stk = realloc(stk, scap * sizeof *stk); }
  stk[sn++] = o;
}
static void drain(void) {
  while (sn) {
    Obj *o = stk[--sn]; Class *k = o->cls;
    if (k->kind == 2) { Obj **e = ARR(o, Obj *); for (u32 i = 0; i < o->len; i++) mark(e[i]); }
    else for (int i = 0; i < k->nrefs; i++) mark(FLD(o, k->refs[i], Obj *));
  }
}
static void maybe(Val v) {                          // racine conservative : la valeur est-elle un vrai objet ?
  uintptr_t p = (uintptr_t)v.p, h = (uintptr_t)heap;
  if (p < h || p >= h + (u64)hiwater * BLK || (p & 15)) return;
  u32 i = (p - h) / BLK, off = (p - h) % BLK; Blk *b = &blk[i];
  if (b->kind == B_SMALL ? off % b->size || off + b->size > BLK : b->kind != B_LARGE || off) return;
  if (((Obj *)p)->cls) mark((Obj *)p);
}
extern Class **classes; extern int nclasses; void strings_mark(void (*)(Obj *));
static void markroot(Obj *o) { mark(o); }
void gc(void) {
  for (int c = 0; c < nsc; c++) {                   // termine le balayage en cours
    Run *r = &vm.run[c]; u8 *p = r->end, *e = r->bend; u32 i = sweeppos[c];
    for (;;) {
      for (; p < e; p += csz[c]) if (!LIVE((Obj *)p)) ((Obj *)p)->cls = 0;
      while (i < hiwater && !(blk[i].kind == B_SMALL && blk[i].sc == c && !blk[i].swept)) i++;
      if (i >= hiwater) break;
      p = heap + (u64)i++ * BLK; e = p + BLK / csz[c] * csz[c];
    }
    *r = (Run){0}; sweeppos[c] = 0;
  }
  for (u32 i = 0; i < hiwater; i++) blk[i].live = 0;
  vm.epoch ^= 1; livebytes = 0; vm.gcs++;
  for (int i = 0; i < nroots; i++) mark(roots[i]);
  strings_mark(markroot);
  for (int i = 0; i < nclasses; i++) { Class *k = classes[i]; mark(k->mirror);
    for (int f = 0; f < k->nf; f++) if ((k->fields[f].flags & ACC_STATIC) && tsuf(*k->fields[f].desc) == 7) mark(k->fields[f].sv.a); }
  mark(vm.exc);
  for (Thread *t = vm.threads; t; t = t->next) {
    mark(t->obj); mark(t->exc); mark(t->wobj);
    if (t->state == T_DEAD) continue;
    Method *m = FM(t->R); Val *e = t->R + (m->nregs > m->nslots ? m->nregs : m->nslots);
    for (Val *p = t->stack; p < e; p++) maybe(*p);
    drain();
  }
  drain();
  for (u32 i = 0; i < hiwater; i++) {
    Blk *b = &blk[i];
    if (b->kind == B_SMALL) { if (b->live) b->swept = 0; else b->kind = B_FREE; }
    else if (b->kind == B_LARGE && !b->live) { u32 n = b->size; for (u32 j = 0; j < n; j++) blk[i + j].kind = B_FREE; i += n - 1; }
  }
  rover = 0; vm.gcbytes = 0; vm.gclimit = livebytes > MINGC ? livebytes : MINGC;
  if (vm.trace) fprintf(stderr, "[gc %d] vivant %llu Ko\n", vm.gcs, (unsigned long long)livebytes >> 10);
}
