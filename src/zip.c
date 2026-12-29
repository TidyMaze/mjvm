// Décompression DEFLATE et index des classes (lib embarquée, .jar, archives).
#include "jvm.h"
typedef struct { const u8 *p, *e; u32 b; int n; } Bits;
static u32 bits(Bits *s, int k) { while (s->n < k) { s->b |= (s->p < s->e ? *s->p++ : 0) << s->n; s->n += 8; } u32 r = s->b & ((1u << k) - 1); s->b >>= k; s->n -= k; return r; }
typedef struct { u16 cnt[16], sym[320]; } Huff;
static void build(Huff *h, const u8 *l, int n) { u16 o[16]; memset(h->cnt, 0, 32); for (int i = 0; i < n; i++) h->cnt[l[i]]++; h->cnt[0] = 0; o[1] = 0; for (int i = 1; i < 15; i++) o[i + 1] = o[i] + h->cnt[i]; for (int i = 0; i < n; i++) if (l[i]) h->sym[o[l[i]]++] = i; }
static int dec(Bits *s, Huff *h) { int c = 0, f = 0, x = 0; for (int l = 1; l < 16; l++) { if (!s->n) { s->b = s->p < s->e ? *s->p++ : 0; s->n = 8; } c |= s->b & 1; s->b >>= 1; s->n--; int k = h->cnt[l]; if (c - k < f) return h->sym[x + c - f]; x += k; f = (f + k) << 1; c <<= 1; } return -1; }
static int inflate_(const u8 *in, u32 il, u8 *out, u32 ol) {
  static const u16 LB[] = { 3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258 }, DB[] = { 1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577 };
  static const u8 LE[] = { 0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0 }, CL[] = { 16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15 };
  Bits s = { in, in + il, 0, 0 }; u32 o = 0; Huff L, D;
  for (int last = 0; !last;) { last = bits(&s, 1); int t = bits(&s, 2); u8 l[320];
    if (!t) { s.n = 0; s.b = 0; if (s.e - s.p < 4) return 0; u32 n = s.p[0] | s.p[1] << 8; s.p += 4; if (n > s.e - s.p || n > ol - o) return 0; memcpy(out + o, s.p, n); s.p += n; o += n; continue; }
    if (t == 3) return 0;
    if (t == 1) { memset(l, 8, 144); memset(l + 144, 9, 112); memset(l + 256, 7, 24); memset(l + 280, 8, 8); build(&L, l, 288); memset(l, 5, 30); build(&D, l, 30); }
    else { int nl = bits(&s, 5) + 257, nd = bits(&s, 5) + 1, nc = bits(&s, 4) + 4; memset(l, 0, 19); for (int i = 0; i < nc; i++) l[CL[i]] = bits(&s, 3); build(&L, l, 19);
      for (int i = 0; i < nl + nd;) { int c = dec(&s, &L); if (c < 0) return 0; if (c < 16) { l[i++] = c; continue; } int v = 0, r; if (c == 16) { if (!i) return 0; v = l[i - 1]; r = 3 + bits(&s, 2); } else r = c == 17 ? 3 + bits(&s, 3) : 11 + bits(&s, 7); if (i + r > nl + nd) return 0; while (r--) l[i++] = v; }
      u8 d[32]; memcpy(d, l + nl, nd); build(&L, l, nl); build(&D, d, nd); }
    for (;;) { int c = dec(&s, &L); if (c < 0) return 0; if (c < 256) { if (o >= ol) return 0; out[o++] = c; continue; } if (c == 256) break; c -= 257; if (c > 28) return 0; u32 n = LB[c] + bits(&s, LE[c]); c = dec(&s, &D); if (c < 0 || c > 29) return 0; u32 k = DB[c] + bits(&s, c < 2 ? 0 : c / 2 - 1); if (k > o || n > ol - o) return 0; while (n--) { out[o] = out[o - k]; o++; } } }
  return o == ol; }

typedef struct { const char *name; const u8 *p; u32 cs, us; } Ent; static Ent *tab; static u32 nt, ct; // la première source gagne
static void add(const char *name, const u8 *p, u32 cs, u32 us) {
  if (nt * 2 >= ct) { Ent *o = tab; u32 oc = ct; ct = oc ? oc * 2 : 1024; tab = xalloc(ct * sizeof *tab); for (u32 i = 0; i < oc; i++) if (o[i].name) { u32 h = (uintptr_t)o[i].name >> 4; while (tab[h & (ct - 1)].name) h++; tab[h & (ct - 1)] = o[i]; } free(o); }
  u32 h = (uintptr_t)name >> 4; while (tab[h & (ct - 1)].name) { if (tab[h & (ct - 1)].name == name) return; h++; } tab[h & (ct - 1)] = (Ent){ name, p, cs, us }; nt++; }
const u8 *res_find(const char *name, u32 *len) {     // name : symbole ; octets décompressés
  if (!ct) return 0; u32 h = (uintptr_t)name >> 4; Ent *e; for (; (e = &tab[h & (ct - 1)])->name; h++) if (e->name == name) { *len = e->us; if (e->cs == e->us) return e->p; u8 *b = xalloc(e->us); if (!inflate_(e->p, e->cs, b, e->us)) { free(b); return 0; } return b; } return 0; }
#define L2(p) ((p)[0] | (p)[1] << 8)
#define L4(p) ((u32)L2(p) | (u32)L2((p) + 2) << 16)
int add_archive(const u8 *b, u32 n) {                // zip/jar, ou [u16 nom][nom][u32 compressé][u32 taille][octets]
  if (n > 22 && b[0] == 'P' && b[1] == 'K') { const u8 *e = b + n - 22; while (e > b && L4(e) != 0x06054b50) e--; if (e <= b) return 0; const u8 *c = b + L4(e + 16);
    for (int k = L2(e + 10); k-- && c + 46 <= e && L4(c) == 0x02014b50;) { int nl = L2(c + 28), m = L2(c + 10); u32 o = L4(c + 42); if (o + 30 > n || (m && m != 8)) return 0; const u8 *h = b + o; h += 30 + L2(h + 26) + L2(h + 28); u32 cs = L4(c + 20), us = L4(c + 24);
      if (h + cs > b + n) return 0; if (us && c[46 + nl - 1] != '/') { int cl = nl > 6 && !memcmp(c + 46 + nl - 6, ".class", 6); add(sym((const char *)c + 46, cl ? nl - 6 : nl), h, m ? cs : us, us); } c += 46 + nl + L2(c + 30) + L2(c + 32); } return 1; }
  for (const u8 *p = b, *e = b + n; p < e;) { u32 l = U2(p), c = S4(p + 2 + l), u = S4(p + 6 + l); add(sym((const char *)p + 2, l), p + 10 + l, c, u); p += 10 + l + c; } return 1; }
int add_file(const char *f) { FILE *h = fopen(f, "rb"); if (!h) return 0; fseek(h, 0, SEEK_END); long z = ftell(h); rewind(h); u8 *b = xalloc(z); int ok = fread(b, 1, z, h) == (size_t)z; fclose(h); return ok && add_archive(b, z); }
