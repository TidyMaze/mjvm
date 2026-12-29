#include "jvm.h"
extern const u8 libdata[]; extern const u32 libsize;
#ifdef __wasm__
#define EXP(n) __attribute__((export_name(#n)))
EXP(vm_alloc) void *vm_alloc(u32 n) { return malloc(n); }
EXP(vm_start) int vm_start(const u8 *ar, u32 n, const char *cls) { heap_init(192ull << 20); vm.jit++; add_archive(ar, n); add_archive(libdata, libsize); int r = vm_boot(cls, 0, 0); out_flush(); return r; }
EXP(vm_step) int vm_step(int ms) { int r = vm_run(ms); out_flush(); return r; }
EXP(vm_nojit) void vm_nojit(void) { vm.jit = -1; }
EXP(vm_trace) void vm_trace(void) { vm.trace = 1; }
EXP(vm_gcs) int vm_gcs(void) { return vm.gcs; }
int main(void) { return 0; }
#else
#include <unistd.h>
int main(int c, char **v) {
  u64 max = 2048ull << 20; int i = 1; vm.jit = 1; int cp = 0; const char *jar = 0; char mc[512];
  for (; i < c && *v[i] == '-'; i++) {
    if (!strcmp(v[i], "-jar") && i + 1 < c) { jar = v[++i]; add_path(jar); cp = 1; i++; break; }
    if (!strcmp(v[i], "-cp") && i + 1 < c) { char *s = strdup(v[++i]); for (char *p = strtok(s, ":"); p; p = strtok(0, ":")) add_path(p); cp = 1; }
    else if (!strncmp(v[i], "-Xmx", 4)) { char *e; max = strtoull(v[i] + 4, &e, 10); max <<= *e == 'g' || *e == 'G' ? 30 : *e == 'k' ? 10 : *e ? 20 : 0; if (max < 8 << 20) max = 8 << 20; }
    else if (!strcmp(v[i], "-Xint")) vm.jit = 0; else if (!strcmp(v[i], "-verbose:gc")) vm.trace = 1; else break; }
  if (jar) { u32 n; const u8 *b = findres("META-INF/MANIFEST.MF", 0, &n), *q = b; for (; b && q < b + n - 12; q++) if (!memcmp(q, "Main-Class: ", 12) && (q == b || q[-1] == '\n')) break;
    if (!b || q >= b + n - 12) { fprintf(stderr, "mjvm: pas de Main-Class dans %s\n", jar); return 1; } int l = 0; for (q += 12; q < b + n && *q > ' ' && l < 511;) mc[l++] = *q++; mc[l] = 0; v[--i] = mc; }
  if (i >= c) { fprintf(stderr, "usage : mjvm [-cp dossier|x.jar[:...]] [-Xint] [-Xmx512m] [-verbose:gc] Classe [args]\n        mjvm [options] -jar x.jar [args]\n"); return 2; }
  if (!cp) add_path(".");
  heap_init(max); add_archive(libdata, libsize);
  if (vm_boot(v[i], c - i - 1, v + i + 1)) return 1;
  for (int r; (r = vm_run(0));) { if (r == -2) { fprintf(stderr, "mjvm: interblocage, tous les threads attendent\n"); return 3; } if (r > 0) usleep(r * 1000); }
  out_flush(); extern int uncaught(void); return uncaught(); }
#endif
int uncaught(void) { Class *k = load("java/lang/Thread"); Field *f = findf(k, sym("failed", -1), 0); return f ? f->sv.i : 0; }
