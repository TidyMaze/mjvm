// Commun aux deux JIT : code à registres après intégration des petites méthodes.
#pragma once
typedef struct { Method *m; int base, vb, up; Ins *at; } Ctx; static Ctx cx[256]; static int ncx; // méthode intégrée, son cadre, l'appelant et l'appel
static Method *M; static Ins *I, **org; static u8 *ctx, rfp[4096]; static u16 home[4096]; static int nv, N, cap, *map0; // home : case mémoire d'un registre virtuel ; des corps voisins partagent la même
static int ud(Ins *i, int *def, u16 *u) { const char *f = opfmt[i->op]; int n = 0; *def = -1; if (f[0] == 'd' && i->a != NOREG) *def = i->a; if (f[0] == 'u') u[n++] = i->a; if (f[1] == 'u') u[n++] = i->b; if (f[2] == 'u') u[n++] = i->c;
  if (HASARGS(i->op)) { u16 *a = (u16 *)(i + 1); for (int k = 0; k < i->b; k++) u[n++] = a[k]; } if ((i->op == SYNCIN || i->op == SYNCOUT) && !(M->flags & ACC_STATIC)) u[n++] = 0; return n; }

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
          const char *p = t->desc + 1; char ty; int s = 0; if (!(t->flags & ACC_STATIC)) { node((Ins){ MOV, cx[k].vb, a[0] + b, 'A' }, o, c); s = 1; } while (*p != ')') { p = dtype(p, &ty); node((Ins){ MOV, cx[k].vb + s, a[s] + b, vt(ty) }, o, c); s += ty == 'J' || ty == 'D' ? 2 : 1; }
          expand(k, x.a); if (g >= 0) js[nj++] = node((Ins){ JMP }, o, c); }
        if (g >= 0) { I[g].b = N - g; node(x, o, c); for (int e = 1; e <= x.c; e++) { Ins y = o[e]; u16 *r = (u16 *)&y; for (int q = 0; q < 8 && (e - 1) * 8 + q < x.b; q++) r[q] += b; node(y, o + e, c); } while (nj--) I[js[nj]].t = N - js[nj]; }
        for (int e = 1; e <= x.c; e++) mp[i + e] = N; i += x.c; continue; }
      node(x, o, c); for (int e = 1; e <= x.c; e++) { mp[i + e] = N; Ins y = o[e]; u16 *r = (u16 *)&y; for (int q = 0; q < 8 && (e - 1) * 8 + q < x.b; q++) r[q] += b; node(y, o + e, c); } i += x.c; continue; }
    if (c && (x.op == RET || x.op == RETV)) { if (x.op == RETV && dst != NOREG) node((Ins){ MOV, dst, x.a, m->ret }, o, c); fix_[nf++] = node((Ins){ JMP }, o, c); continue; }
    if (x.op == TSWITCH || x.op == LSWITCH) { Switch *s = x.p; int z = sizeof *s + 4 * s->n * (1 + (x.op == LSWITCH)); Switch *q = xalloc(z); memcpy(q, s, z); x.p = q; x.b = i & 0xFFFF; x.c = i >> 16; }
    node(x, o, c); }
  mp[n] = N; for (int k = 0; k < nf; k++) I[fix_[k]].t = N - fix_[k];
  for (int j = s0; j < N; j++) { if (ctx[j] != c) continue; Ins *x = &I[j]; int i = org[j] - m->ins; if (HASARGS(x->op)) { j += x->c; continue; } if (org[j]->op != x->op) continue;
    if (x->op >= IJEQ && x->op <= JMP) x->t = mp[i + org[j]->t] - j; else if (x->op == TSWITCH || x->op == LSWITCH) { Switch *s = x->p; s->def = mp[i + s->def] - j; for (u32 k = 0; k < s->n; k++) { i32 *t = &s->t[x->op == TSWITCH ? k : 2 * k + 1]; *t = mp[i + *t] - j; } } }
  free(fix_); if (c) free(mp); else map0 = mp; }

