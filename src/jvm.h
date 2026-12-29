// mjvm : JVM compacte. Un seul binaire, zéro dépendance.
#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
typedef uint8_t u8; typedef uint16_t u16; typedef uint32_t u32; typedef uint64_t u64;
typedef int8_t i8; typedef int16_t i16; typedef int32_t i32; typedef int64_t i64;
typedef struct Class Class; typedef struct Method Method; typedef struct Obj Obj; typedef struct Thread Thread;
typedef union Val { i32 i; i64 j; u64 u; float f; double d; Obj *a; void *p; } Val;
typedef Val (*Native)(Val *);
#define LIKELY(x) __builtin_expect(!!(x),1)
#define UNLIKELY(x) __builtin_expect(!!(x),0)
#if defined(__x86_64__) && defined(__linux__) && !defined(NOJIT)
#define JIT 1
#define JIT_X64 1
#define HOT 400                                    // appels + tours de boucle avant compilation
#elif defined(__wasm__) && !defined(NOJIT)
#define JIT 1
#define JIT_WASM 1
#define HOT 1500                                   // un module WASM par méthode : compiler coûte plus cher
#else
#define HOT 400
#endif

// ---- Objets : en-tête 16 o en 64 bits. Champs dès l'offset HDR (réutilise len).
struct Obj { Class *cls; u32 lw, len;   // lw : bit0 marque GC, 2-19 compteur, 20-31 thread propriétaire
#ifdef __wasm__
  u32 pad;
#endif
};
#define DATA 16                                    // début des données d'un tableau
#define HDR ((u32)offsetof(Obj,len))
#define ARR(o,T) ((T*)((u8*)(o)+DATA))
#define FLD(o,off,T) (*(T*)((u8*)(o)+(off)))

// ---- Instructions internes : code à registres, 16 octets, dérivé du bytecode à pile
typedef struct Ins { u16 op, a, b, c; union { struct { i32 i, t; }; i64 j; u64 u; void *p; Method *m; Class *k; }; } Ins;
#define NOREG 0xFFFF
// Format a,b,c : d=écrit  u=lit  -=rien
#define BIN(X,n) X(n,"duu")
#define BINI(X,n) X(n,"du-")
#define OPS(X) X(NOP,"---") X(MOV,"du-") X(LDC,"d--") \
 BIN(X,IADD) BIN(X,ISUB) BIN(X,IMUL) BIN(X,IDIV) BIN(X,IREM) BIN(X,ISHL) BIN(X,ISHR) BIN(X,IUSHR) BIN(X,IAND) BIN(X,IOR) BIN(X,IXOR) \
 BIN(X,LADD) BIN(X,LSUB) BIN(X,LMUL) BIN(X,LDIV) BIN(X,LREM) BIN(X,LSHL) BIN(X,LSHR) BIN(X,LUSHR) BIN(X,LAND) BIN(X,LOR) BIN(X,LXOR) \
 BINI(X,IADDI) BINI(X,ISUBI) BINI(X,IMULI) BINI(X,IDIVI) BINI(X,IREMI) BINI(X,ISHLI) BINI(X,ISHRI) BINI(X,IUSHRI) BINI(X,IANDI) BINI(X,IORI) BINI(X,IXORI) \
 BINI(X,LADDI) BINI(X,LSUBI) BINI(X,LMULI) BINI(X,LDIVI) BINI(X,LREMI) BINI(X,LSHLI) BINI(X,LSHRI) BINI(X,LUSHRI) BINI(X,LANDI) BINI(X,LORI) BINI(X,LXORI) \
 BIN(X,FADD) BIN(X,FSUB) BIN(X,FMUL) BIN(X,FDIV) BIN(X,FREM) BIN(X,DADD) BIN(X,DSUB) BIN(X,DMUL) BIN(X,DDIV) BIN(X,DREM) \
 X(INEG,"du-") X(LNEG,"du-") X(FNEG,"du-") X(DNEG,"du-") X(DSQRT,"du-") \
 X(I2L,"du-") X(I2F,"du-") X(I2D,"du-") X(L2I,"du-") X(L2F,"du-") X(L2D,"du-") X(F2I,"du-") X(F2L,"du-") X(F2D,"du-") \
 X(D2I,"du-") X(D2L,"du-") X(D2F,"du-") X(I2B,"du-") X(I2C,"du-") X(I2S,"du-") \
 BIN(X,LCMP) BIN(X,FCMPL) BIN(X,FCMPG) BIN(X,DCMPL) BIN(X,DCMPG) \
 X(IJEQ,"uu-") X(IJNE,"uu-") X(IJLT,"uu-") X(IJGE,"uu-") X(IJGT,"uu-") X(IJLE,"uu-") \
 X(IJEQI,"u--") X(IJNEI,"u--") X(IJLTI,"u--") X(IJGEI,"u--") X(IJGTI,"u--") X(IJLEI,"u--") \
 X(LJEQ,"uu-") X(LJNE,"uu-") X(LJLT,"uu-") X(LJGE,"uu-") X(LJGT,"uu-") X(LJLE,"uu-") \
 X(LJEQI,"u--") X(LJNEI,"u--") X(LJLTI,"u--") X(LJGEI,"u--") X(LJGTI,"u--") X(LJLEI,"u--") \
 X(FJLT,"uu-") X(FJNLT,"uu-") X(FJLE,"uu-") X(FJNLE,"uu-") X(FJEQ,"uu-") X(FJNE,"uu-") \
 X(DJLT,"uu-") X(DJNLT,"uu-") X(DJLE,"uu-") X(DJNLE,"uu-") X(DJEQ,"uu-") X(DJNE,"uu-") \
 X(AJEQ,"uu-") X(AJNE,"uu-") X(AJNULL,"u--") X(AJNNULL,"u--") X(JMP,"---") X(TSWITCH,"u--") X(LSWITCH,"u--") \
 X(ARRLEN,"du-") BIN(X,ALD_B) BIN(X,ALD_C) BIN(X,ALD_S) BIN(X,ALD_I) BIN(X,ALD_J) BIN(X,ALD_F) BIN(X,ALD_D) BIN(X,ALD_A) \
 X(AST_B,"uuu") X(AST_C,"uuu") X(AST_S,"uuu") X(AST_I,"uuu") X(AST_J,"uuu") X(AST_F,"uuu") X(AST_D,"uuu") X(AST_A,"uuu") \
 X(GETF_B,"du-") X(GETF_C,"du-") X(GETF_S,"du-") X(GETF_I,"du-") X(GETF_J,"du-") X(GETF_F,"du-") X(GETF_D,"du-") X(GETF_A,"du-") \
 X(PUTF_B,"uu-") X(PUTF_C,"uu-") X(PUTF_S,"uu-") X(PUTF_I,"uu-") X(PUTF_J,"uu-") X(PUTF_F,"uu-") X(PUTF_D,"uu-") X(PUTF_A,"uu-") \
 X(GETS,"d--") X(PUTS,"u--") X(NEW,"d--") X(NEWARR,"du-") X(CAST,"u--") X(INST,"du-") \
 X(INVS,"d--") X(INVSP,"d--") X(INVV,"d--") X(INVI,"d--") X(MKLAM,"d--") X(CONCAT,"d--") X(MULTI,"d--") X(TYPESW,"duu") \
 X(RET,"---") X(RETV,"u--") X(THROW,"u--") X(MONIN,"u--") X(MONOUT,"u--") X(SYNCIN,"---") X(SYNCOUT,"---") \
 X(CLDONE,"---") X(THEND,"---") \
 /* internes au JIT : test de null, gardes de classe et de méthode devant un corps intégré */ \
 X(GCHK,"u--") X(GUARD,"u--") X(GUARDV,"u--") \
 /* non résolus : se remplacent eux-mêmes à la première exécution */ \
 X(RGETF,"du-") X(RPUTF,"uu-") X(RGETS,"d--") X(RPUTS,"u--") X(RNEW,"d--") X(RNEWARR,"du-") X(RCAST,"u--") X(RINST,"du-") \
 X(RINV,"d--") X(INVSC,"d--") X(RINDY,"d--") X(RMULTI,"d--") X(RCLS,"d--")
enum {
#define X(n,f) n,
OPS(X)
#undef X
NOPS };
#define HASARGS(o) (((o)>=INVS&&(o)<=MULTI)||((o)>=RINV&&(o)<=RMULTI))   // registres d'arguments dans les Ins suivantes

typedef struct { u8 tag; u16 x, y; union { i32 i; i64 j; double d; float f; const char *s; Class *k; }; } CP;
typedef struct { const char *name, *desc; u16 flags; u32 off; Class *cls; Val sv; } Field;
typedef struct { u16 s, e, h, type; } Exc;          // table d'exceptions (pc bytecode)
typedef struct { u32 lo, n; i32 def, t[]; } Switch; // tableswitch : t[i] ; lookupswitch : t[2i]=clé, t[2i+1]=cible
typedef struct { Method *im; u32 n; struct { Class *k; Method *m; } e[4]; } ICall; // site d'interface : cache de 4 classes
struct Method {
  u8 *jcode;                                        // offset 0, utilisé par le JIT
  Class *cls; const char *name, *desc; Native fn;
  u16 flags, nslots, ml, ms, nregs, excreg; i16 vidx; char ret; u8 nojit, isclinit, gen, over;                // over : redéfinie par une sous-classe chargée
  u8 *code; u32 clen; Exc *ex; int nex; u8 *lines; int nlines;
  Ins *ins; u32 nins; u16 *bpc; u8 *rfp; i32 *ht;   // rfp[r]=1 : registre flottant ; ht[i] : Ins du handler i
  u32 hot, exits; u32 *jmap;
};
struct Class {
  const char *name; Class *super, *supers[8]; int depth; u16 flags; u8 state, kind, etype, eshift; // kind : 0 sans réf, 1 objet, 2 tableau de réf
  Class *elem, *arr; CP *cp; Class **ifs; int nifs; Class **allif; int nall;
  Field *fields; int nf; Method *methods; int nm; Method **vt; int nvt;
  u32 isize; u32 *refs; int nrefs; Thread *initby; Obj *mirror; const char *src; u8 *bsm; int nbsm;
};
enum { C_LOADED, C_RUNNING, C_DONE, C_ERROR };
enum { ACC_PRIVATE=2, ACC_STATIC=8, ACC_FINAL=16, ACC_SYNC=32, ACC_NATIVE=256, ACC_INTERFACE=512, ACC_ABSTRACT=1024 };

// ---- Cadres : sur la pile du thread Java, jamais sur la pile C => bascule de thread triviale, même en WASM
#define FHS 3
#define FM(R) (*(Method**)&(R)[-3])
#define FPC(R) (*(Ins**)&(R)[-2])
#define FPREV(R) (*(Val**)&(R)[-1])
enum { T_RUN, T_BLOCKED, T_WAITING, T_RELOCK, T_SLEEP, T_DEAD };
struct Thread { Thread *next; Obj *obj, *exc, *wobj; Val *stack, *limit, *R; u32 id, cnt; i64 wake; u8 state, intr, daemon; };

#define NSC 64
typedef struct { u8 *cur, *end, *bend; } Run;
typedef struct {                                    // r15 dans le code JIT
  Val *limit, *R; Ins *pc; Val ret; void *sp, *jsp; int depth; i32 budget; u32 epoch;
  Run run[NSC]; Obj *exc; Method *outer; Thread *cur, *threads; u8 resched;
  u64 gcbytes, gclimit; int gcs; u32 nthreads; int jit, trace;
  Class *Object, *String, *ClassC, *Thread_, *Throwable; u32 oval, omsg, otrace, otptr, ocptr;
} VM;
extern VM vm;

const char *sym(const char *s, int n); 
Class *load(const char *name); Class *arrayof(Class *); Class *cpclass(Class *, int);
Method *icfind(ICall *, Class *); Method *findm(Class *, const char *name, const char *desc); Method *lookup(Class *, Method *im);
Field *findf(Class *, const char *name, const char *desc);
int subclass(Class *s, Class *t);
Obj *alloc(Class *, u32 size); Obj *newarr(Class *acls, i32 n); void gc(void); void heap_init(u64 max);
Obj *newstr(const char *utf8); Obj *newstrn(const u16 *, int); Obj *intern(Obj *); char *cstr(Obj *); void addroot(Obj *);
Obj *mirror(Class *);
void throwc(const char *cls, const char *fmt, ...);
void fill_trace(Obj *ex);
int fmt_double(char *, double, int isfloat);
void translate(Method *); 
Ins *emit(int op, int a, int b, int c); int insleft(void);
Class *mklambda(Class *k, const char *name, const char *desc, u8 *bsm);
Native find_native(const char *cls, const char *name);
int lock(Obj *); int unlock(Obj *); void wakeall(Obj *);
int slowop(Val *R, Ins *pc);
Thread *newthread(Obj *); void out_flush(void); void out_write(int fd, const char *, int); i64 now_ns(void);
int vm_boot(const char *mainclass, int argc, char **argv); int vm_run(int slice_ms);
int add_archive(const u8 *, u32); int add_file(const char *); const u8 *res_find(const char *name, u32 *len); const u8 *findres(const char *name, int isclass, u32 *len); void add_path(const char *);
int jit_init(void); int jit_compile(Method *); int jit_enter(void *code, Val *R); void *jit_addr(Method *, u32 off);
extern u8 *jstub_enter, *jstub_native; extern const char *opfmt[]; extern const char *opname[];
static inline const char *dtype(const char *p, char *t) { // lit un type de descripteur
  char c = *p; *t = c;
  if (c == '[') { while (*p == '[') p++; if (*p == 'L') while (*p != ';') p++; *t = 'A'; }
  else if (c == 'L') { while (*p != ';') p++; *t = 'A'; }
  return p + 1; }
static inline char vt(char t) { return t=='J'||t=='F'||t=='D'||t=='A'||t=='V' ? t : 'I'; }
static inline int tsuf(char t) { switch (t) { case 'Z': case 'B': return 0; case 'C': return 1; case 'S': return 2; case 'I': return 3; case 'J': return 4; case 'F': return 5; case 'D': return 6; } return 7; }
static inline int tsize(char t) { static const u8 z[] = {1,2,2,4,8,4,8,sizeof(void*)}; return z[tsuf(t)]; }
#define U2(p) ((p)[0]<<8|(p)[1])
#define S4(p) ((i32)((u32)(p)[0]<<24|(p)[1]<<16|(p)[2]<<8|(p)[3]))
static inline void *xalloc(size_t n) { void *p = calloc(1, n ? n : 1); if (!p) { fputs("mjvm: mémoire épuisée\n", stderr); exit(1); } return p; }
