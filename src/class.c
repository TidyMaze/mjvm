// Chargement et liaison des classes.
#include "jvm.h"
#include <stdarg.h>
#include <limits.h>
VM vm;
Class **classes; int nclasses;
// ---- Symboles uniques : comparaison par pointeur
static const char **syms; static u32 nsyms, symcap;
static u32 hashn(const char *s, int n) { u32 h = 2166136261u; while (n--) h = (h ^ (u8)*s++) * 16777619u; return h; }
const char *sym(const char *s, int n) {
  if (n < 0) n = strlen(s);
  if (nsyms * 2 >= symcap) { const char **o = syms; u32 oc = symcap; symcap = oc ? oc * 2 : 4096; syms = xalloc(symcap * sizeof *syms);
    for (u32 i = 0; i < oc; i++) if (o[i]) { u32 h = hashn(o[i], strlen(o[i])); while (syms[h & (symcap - 1)]) h++; syms[h & (symcap - 1)] = o[i]; } free(o); }
  u32 h = hashn(s, n);
  for (;; h++) { const char **e = &syms[h & (symcap - 1)];
    if (!*e) { char *c = xalloc(n + 1); memcpy(c, s, n); nsyms++; return *e = c; }
    if (!strncmp(*e, s, n) && !(*e)[n]) return *e; }
}
// ---- Sources : archives indexées (zip.c) puis dossiers
static const char *paths[16]; static int npaths;
void add_path(const char *p) { int l = strlen(p); if (l > 4 && !strcmp(p + l - 4, ".jar")) { if (!add_file(p)) fprintf(stderr, "mjvm: %s illisible\n", p); } else if (npaths < 16) paths[npaths++] = p; }
const u8 *findres(const char *name, int isclass, u32 *len) {
  const u8 *r = res_find(sym(name, -1), len); if (r) return r;
  for (int i = 0; i < npaths; i++) { char f[1024]; snprintf(f, sizeof f, isclass ? "%s/%s.class" : "%s/%s", paths[i], name);
    FILE *h = fopen(f, "rb"); if (!h) continue; fseek(h, 0, SEEK_END); long z = ftell(h); rewind(h); if (z < 0 || z == LONG_MAX) { fclose(h); continue; }
    u8 *b = xalloc(z); if (fread(b, 1, z, h) != (size_t)z) z = 0; fclose(h); *len = z; return b; }
  return 0;
}
int subclass(Class *s, Class *t) {
  if (s == t) return 1;
  if (t->flags & ACC_INTERFACE) { for (int i = 0; i < s->nall; i++) if (s->allif[i] == t) return 1; return 0; }
  if (t->elem) return s->elem && !s->etype && !t->etype && subclass(s->elem, t->elem);
  if (t->depth < 8) return s->supers[t->depth] == t;
  while (s && s != t) s = s->super; return s != 0;
}
static void reg(Class *k) { if (!(nclasses & (nclasses + 1))) classes = realloc(classes, (nclasses + 1) * 2 * sizeof *classes); classes[nclasses++] = k; }
#define HC 4096
static Class *chash[HC];
static Class *getc_(const char *s) { u32 h = ((uintptr_t)s >> 4) & (HC - 1); if (chash[h] && chash[h]->name == s) return chash[h];
  for (int i = 0; i < nclasses; i++) if (classes[i]->name == s) return chash[h] = classes[i]; return 0; }
static void setsuper(Class *k, Class *s) {
  k->super = s; if (s) { memcpy(k->supers, s->supers, sizeof k->supers); k->depth = s->depth + 1; } if (k->depth < 8) k->supers[k->depth] = k; }
Class *arrayof(Class *e) {
  if (e->arr) return e->arr;
  char b[1024]; snprintf(b, sizeof b, e->elem || e->etype ? "[%s" : "[L%s;", e->name);
  Class *k = xalloc(sizeof *k); k->name = sym(b, -1); k->elem = e; k->kind = 2; k->eshift = sizeof(void *) == 8 ? 3 : 2; k->state = C_DONE;
  Class *o = load("java/lang/Object"); setsuper(k, o); k->vt = o->vt; k->nvt = o->nvt; reg(k); return e->arr = k;
}
static Class *primarr(char t) {                     // tableau primitif ; elem = pseudo-classe primitive
  static Class *pa[128]; if (pa[(int)t]) return pa[(int)t];
  Class *p = xalloc(sizeof *p); p->name = sym(&t, 1); p->etype = t; p->state = C_DONE; p->depth = 99;
  Class *k = arrayof(p); k->etype = t; k->kind = 0; k->eshift = __builtin_ctz(tsize(t)); return pa[(int)t] = k;
}
Class *cpclass(Class *k, int i) { CP *c = &k->cp[i]; if (c->tag == 7) { Class *r = load(k->cp[c->x].s); if (!r) return 0; c->k = r; c->tag = 107; } return c->k; }
Field *findf(Class *k, const char *n, const char *d) {
  for (Class *c = k; c; c = c->super) { for (int i = 0; i < c->nf; i++) if (c->fields[i].name == n && (!d || c->fields[i].desc == d)) return &c->fields[i]; }
  for (Class *c = k; c; c = c->super) for (int j = 0; j < c->nall; j++) for (int i = 0; i < c->allif[j]->nf; i++) if (c->allif[j]->fields[i].name == n) return &c->allif[j]->fields[i];
  return 0; }
static Method *own(Class *c, const char *n, const char *d) { for (int i = 0; i < c->nm; i++) if (c->methods[i].name == n && c->methods[i].desc == d) return &c->methods[i]; return 0; }
Method *findm(Class *k, const char *n, const char *d) {
  Method *m, *best = 0;
  for (Class *c = k; c; c = c->super) if ((m = own(c, n, d))) return m;
  for (int j = 0; j < k->nall; j++) if ((m = own(k->allif[j], n, d)) && !(m->flags & ACC_STATIC))
    if (!best || ((best->flags & ACC_ABSTRACT) && !(m->flags & ACC_ABSTRACT)) || (!(m->flags & ACC_ABSTRACT) && subclass(m->cls, best->cls))) best = m;
  return best; }
Method *lookup(Class *k, Method *im) {              // appel d'interface, cache global
  static struct { Class *k; Method *im, *m; } cache[2048];
  u32 h = (((uintptr_t)k >> 5) ^ ((uintptr_t)im >> 4) * 31) & 2047;
  if (cache[h].k == k && cache[h].im == im) return cache[h].m;
  Method *m = 0; for (Class *c = k; c; c = c->super) if ((m = own(c, im->name, im->desc)) && !(m->flags & (ACC_STATIC | ACC_PRIVATE | ACC_ABSTRACT))) break; else m = 0;
  if (!m) { m = findm(k, im->name, im->desc); if (m && m->flags & ACC_ABSTRACT) { // une classe abstraite peut masquer un défaut
      for (int j = 0; j < k->nall; j++) { Method *x = own(k->allif[j], im->name, im->desc); if (x && !(x->flags & (ACC_ABSTRACT | ACC_STATIC)) && ((m->flags & ACC_ABSTRACT) || subclass(x->cls, m->cls))) m = x; } } }
  cache[h].k = k; cache[h].im = im; cache[h].m = m; return m; }

Method *icfind(ICall *ic, Class *k) { for (int i = 0; i < 4; i++) if (ic->e[i].k == k) return ic->e[i].m; Method *m = lookup(k, ic->im); if (m) { u32 i = ic->n < 4 ? ic->n : 3; ic->n += ic->n < 100; ic->e[i].k = k; ic->e[i].m = m; } return m; }

void method_init(Method *m) {                       // slots d'arguments et type de retour
  const char *p = m->desc + 1; char t; m->nslots = !(m->flags & ACC_STATIC);
  while (*p != ')') { p = dtype(p, &t); m->nslots += t == 'J' || t == 'D' ? 2 : 1; }
  dtype(p + 1, &t); m->ret = vt(t); m->jcode = m->fn ? jstub_native : jstub_enter; m->vidx = -1; }

void link_class(Class *k) {
  Class *s = k->super;
  // interfaces aplaties
  int cap = (s ? s->nall : 0); for (int i = 0; i < k->nifs; i++) cap += 1 + k->ifs[i]->nall;
  k->allif = xalloc(cap * sizeof *k->allif); 
  #define ADDIF(x) do { Class *q = (x); int j = 0; while (j < k->nall && k->allif[j] != q) j++; if (j == k->nall) k->allif[k->nall++] = q; } while (0)
  if (s) for (int i = 0; i < s->nall; i++) ADDIF(s->allif[i]);
  for (int i = 0; i < k->nifs; i++) { ADDIF(k->ifs[i]); for (int j = 0; j < k->ifs[i]->nall; j++) ADDIF(k->ifs[i]->allif[j]); }
  // disposition des champs : du plus grand au plus petit, trou de 4 o comblé
  u32 off = s ? s->isize : HDR; int nr = s ? s->nrefs : 0; k->refs = xalloc((nr + k->nf) * 4); if (nr) memcpy(k->refs, s->refs, nr * 4);
  for (int z = 8; z; z >>= 1) for (int i = 0; i < k->nf; i++) { Field *f = &k->fields[i]; if ((f->flags & ACC_STATIC) || tsize(*f->desc) != z || f->off) continue;
    if (z == 8 && (off & 7)) { for (int j = 0; j < k->nf; j++) { Field *g = &k->fields[j]; if (!(g->flags & ACC_STATIC) && !g->off && tsize(*g->desc) == 4 && (off & 3) == 0 && (off & 7) == 4) { g->off = off; off += 4; if (tsuf(*g->desc) == 7) k->refs[nr++] = g->off; break; } } }
    off = (off + z - 1) & ~(z - 1); f->off = off; off += z; if (tsuf(*f->desc) == 7) k->refs[nr++] = f->off; }
  k->isize = off; k->nrefs = nr; k->kind = nr > 0;
  // vtable
  k->vt = xalloc(((s ? s->nvt : 0) + k->nm) * sizeof *k->vt); if (s) memcpy(k->vt, s->vt, (k->nvt = s->nvt) * sizeof *k->vt);
  if (!(k->flags & ACC_INTERFACE)) for (int i = 0; i < k->nm; i++) { Method *m = &k->methods[i]; if ((m->flags & (ACC_STATIC | ACC_PRIVATE)) || *m->name == '<') continue;
    int v = 0; while (v < k->nvt && !(k->vt[v]->name == m->name && k->vt[v]->desc == m->desc)) v++;
    m->vidx = v; if (v < k->nvt) k->vt[v]->over = 1; k->vt[v] = m; if (v == k->nvt) k->nvt++; }
  reg(k);
}
static Class *parse(const u8 *p) {
  Class *k = xalloc(sizeof *k); p += 8; int n = U2(p); p += 2; CP *cp = k->cp = xalloc(n * sizeof *cp);
  for (int i = 1; i < n; i++) { CP *c = &cp[i]; c->tag = *p++; 
    switch (c->tag) {
      case 1: c->s = sym((const char *)p + 2, U2(p)); p += 2 + U2(p); break;
      case 3: case 4: c->i = S4(p); p += 4; break;
      case 5: case 6: c->j = (i64)S4(p) << 32 | (u32)S4(p + 4); p += 8; i++; break;
      case 7: case 8: case 16: case 19: case 20: c->x = U2(p); p += 2; break;
      case 15: c->x = *p; c->y = U2(p + 1); p += 3; break;
      default: c->x = U2(p); c->y = U2(p + 2); p += 4; } }
  k->flags = U2(p); k->name = cp[cp[U2(p + 2)].x].s; int si = U2(p + 4); k->nifs = U2(p + 6); p += 8;
  k->ifs = xalloc(k->nifs * sizeof *k->ifs); 
  Class *s = si ? cpclass(k, si) : 0; if (si && !s) return 0; setsuper(k, s);
  for (int i = 0; i < k->nifs; i++, p += 2) if (!(k->ifs[i] = cpclass(k, U2(p)))) return 0;
  k->nf = U2(p); p += 2; k->fields = xalloc(k->nf * sizeof(Field));
  for (int i = 0; i < k->nf; i++) { Field *f = &k->fields[i]; f->cls = k; f->flags = U2(p); f->name = cp[U2(p + 2)].s; f->desc = cp[U2(p + 4)].s; int na = U2(p + 6); p += 8;
    while (na--) { if (!strcmp(cp[U2(p)].s, "ConstantValue") && (f->flags & ACC_STATIC)) { CP *c = &cp[U2(p + 6)]; if (c->tag == 8) f->sv.a = intern(newstr(cp[c->x].s)); else if (c->tag == 3 || c->tag == 4) f->sv.i = c->i; else f->sv.j = c->j; } p += 6 + S4(p + 2); } }
  k->nm = U2(p); p += 2; k->methods = xalloc(k->nm * sizeof(Method));
  for (int i = 0; i < k->nm; i++) { Method *m = &k->methods[i]; m->cls = k; m->flags = U2(p); m->name = cp[U2(p + 2)].s; m->desc = cp[U2(p + 4)].s; int na = U2(p + 6); p += 8;
    while (na--) { if (!strcmp(cp[U2(p)].s, "Code")) { const u8 *q = p + 6; m->ms = U2(q); m->ml = U2(q + 2); m->clen = S4(q + 4); m->code = (u8 *)q + 8; q += 8 + m->clen;
        m->nex = U2(q); q += 2; m->ex = xalloc(m->nex * sizeof(Exc)); for (int e = 0; e < m->nex; e++, q += 8) m->ex[e] = (Exc){ U2(q), U2(q + 2), U2(q + 4), U2(q + 6) };
        int ca = U2(q); q += 2; while (ca--) { if (!strcmp(cp[U2(q)].s, "LineNumberTable")) { m->nlines = U2(q + 6); m->lines = (u8 *)q + 8; } q += 6 + S4(q + 2); } }
      p += 6 + S4(p + 2); }
    if (m->flags & ACC_NATIVE) { m->fn = find_native(k->name, m->name); if (!m->fn) { fprintf(stderr, "mjvm: natif absent %s.%s%s\n", k->name, m->name, m->desc); } }
    m->isclinit = !strcmp(m->name, "<clinit>"); method_init(m); }
  int na = U2(p); p += 2;
  while (na--) { const char *a = cp[U2(p)].s; if (!strcmp(a, "SourceFile")) k->src = cp[U2(p + 6)].s; else if (!strcmp(a, "BootstrapMethods")) k->bsm = (u8 *)p + 8; p += 6 + S4(p + 2); }
  link_class(k); return k;
}
Class *load(const char *name) {                     // nom interne "a/B", "[I" ou "[La/B;" ; NULL si introuvable (exception posée)
  const char *s = sym(name, -1); Class *k = getc_(s); if (k) return k;
  if (*s == '[') { if (s[1] == '[') { k = load(s + 1); return k ? arrayof(k) : 0; }
    if (s[1] != 'L') return primarr(s[1]); char b[1024]; snprintf(b, sizeof b, "%.*s", (int)strlen(s) - 3, s + 2); k = load(b); return k ? arrayof(k) : 0; }
  u32 n; const u8 *p = findres(s, 1, &n);
  if (!p || n < 10 || S4(p) != (i32)0xCAFEBABE) { if (!vm.Throwable) { fprintf(stderr, "mjvm: classe introuvable %s\n", s); exit(1); } throwc("java/lang/NoClassDefFoundError", "%s", s); return 0; }
  return parse(p);
}
Obj *mirror(Class *k) { if (!k->mirror) { Obj *o = alloc(vm.ClassC, vm.ClassC->isize); FLD(o, vm.ocptr, i64) = (i64)(uintptr_t)k; k->mirror = o; } return k->mirror; }

// ---- Chaînes
static Obj **stab; static u32 ns, scap_;
static u32 shash(Obj *s) { Obj *v = FLD(s, vm.oval, Obj *); u32 h = 0; for (u32 i = 0; i < v->len; i++) h = h * 31 + ARR(v, u16)[i]; return h; }
static int seq(Obj *a, Obj *b) { Obj *x = FLD(a, vm.oval, Obj *), *y = FLD(b, vm.oval, Obj *); return x->len == y->len && !memcmp(ARR(x, u8), ARR(y, u8), x->len * 2); }
void strings_mark(void (*f)(Obj *)) { for (u32 i = 0; i < scap_; i++) f(stab[i]); }
Obj *intern(Obj *s) {
  if (ns * 2 >= scap_) { Obj **o = stab; u32 oc = scap_; scap_ = oc ? oc * 2 : 1024; stab = xalloc(scap_ * sizeof *stab);
    for (u32 i = 0; i < oc; i++) if (o[i]) { u32 h = shash(o[i]); while (stab[h & (scap_ - 1)]) h++; stab[h & (scap_ - 1)] = o[i]; } free(o); }
  for (u32 h = shash(s);; h++) { Obj **e = &stab[h & (scap_ - 1)]; if (!*e) { ns++; return *e = s; } if (seq(*e, s)) return *e; }
}
Obj *newstrn(const u16 *c, int n) { Obj *a = newarr(load("[C"), n); if (!a) return 0; if (c) memcpy(ARR(a, u16), c, n * 2); Obj *s = alloc(vm.String, vm.String->isize); if (s) FLD(s, vm.oval, Obj *) = a; return s; }
Obj *newstr(const char *u) {
  int n = 0, l = strlen(u); u16 *b = malloc(l * 2 + 2);
  for (const u8 *p = (const u8 *)u; *p;) { u32 c = *p++;                // UTF-8 (4 o acceptés) et variante "modifiée" de la JVM
    if (c >= 0xF0) { c = (c & 7) << 18 | (p[0] & 63) << 12 | (p[1] & 63) << 6 | (p[2] & 63); p += 3; c -= 0x10000; b[n++] = 0xD800 | c >> 10; b[n++] = 0xDC00 | (c & 1023); continue; }
    if (c >= 0xE0) { c = (c & 15) << 12 | (p[0] & 63) << 6 | (p[1] & 63); p += 2; } else if (c >= 0xC0) c = (c & 31) << 6 | (*p++ & 63);
    b[n++] = c; }
  Obj *s = newstrn(b, n); free(b); return s; }
char *cstr(Obj *s) {                                // UTF-8, à libérer
  if (!s) return strdup("null"); Obj *v = FLD(s, vm.oval, Obj *); u16 *c = ARR(v, u16); char *b = malloc(v->len * 3 + 1), *q = b;
  for (u32 i = 0; i < v->len; i++) { u32 x = c[i];
    if (x >= 0xD800 && x < 0xDC00 && i + 1 < v->len) { x = 0x10000 + ((x & 1023) << 10) + (c[++i] & 1023); *q++ = 0xF0 | x >> 18; *q++ = 0x80 | (x >> 12 & 63); *q++ = 0x80 | (x >> 6 & 63); *q++ = 0x80 | (x & 63); }
    else if (x < 128) *q++ = x; else if (x < 0x800) { *q++ = 0xC0 | x >> 6; *q++ = 0x80 | (x & 63); } else { *q++ = 0xE0 | x >> 12; *q++ = 0x80 | (x >> 6 & 63); *q++ = 0x80 | (x & 63); } }
  *q = 0; return b; }
void throwc(const char *cls, const char *fmt, ...) {
  Class *k = load(cls); if (!k) return; Obj *o = alloc(k, k->isize); if (!o) { fputs("mjvm: tas épuisé\n", stderr); out_flush(); exit(1); }
  if (fmt) { char b[2048]; va_list ap; va_start(ap, fmt); vsnprintf(b, sizeof b, fmt, ap); va_end(ap); 
    if (strncmp(cls, "java/lang/NoClass", 17)) for (char *q = b; *q; q++) if (*q == '/' && q[1] != ' ') *q = '.';
    FLD(o, vm.omsg, Obj *) = newstr(b); }
  fill_trace(o); vm.exc = o; }
