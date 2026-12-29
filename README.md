<div align="center">

# ☕ mjvm

**A whole JVM in 424 KB. JIT included.**

Written from scratch in C. Runs modern Java 21 on Linux and in your browser.

![Java 21](https://img.shields.io/badge/Java-21-ff5a36)
![C](https://img.shields.io/badge/C-~1.8k_dense_lines-2b6cb0)
![Dependencies](https://img.shields.io/badge/dependencies-libc_only-2ea043)
![WebAssembly](https://img.shields.io/badge/WebAssembly-with_JIT-654ff0)
![License](https://img.shields.io/badge/license-MIT-lightgrey)

</div>

```console
$ javac Hello.java
$ out/mjvm -cp . Hello       # starts, runs and exits in about 4 ms
Hello!
```

- ⚡ **Fast.** Two JITs, x86-64 and WebAssembly, with inlining and polymorphic inline caches. Beats HotSpot on some benchmarks, loses on others. All numbers are below.
- 🪶 **Tiny.** One 424 KB binary holds the VM, the JIT, the GC and the Java library.
- 🆕 **Modern Java.** Records, sealed types, pattern matching, lambdas, streams, green threads, `CompletableFuture`.
- 🌍 **Runs in the browser.** The VM compiles your hot Java methods to WebAssembly on the fly.
- 🔬 **Checked against the real thing.** Hundreds of random Java programs, output compared with HotSpot.

## 🚀 Quick start

```bash
git clone https://github.com/TidyMaze/mjvm && cd mjvm
make                                  # needs gcc and a JDK 21 (for javac)

out/mjvm -cp . MyProg                 # a class
out/mjvm -jar app.jar                 # a jar
```

An HTTP server, in one file:

```bash
mkdir -p out/e && javac -d out/e examples/Serveur.java
out/mjvm -cp out/e Serveur 8080
curl localhost:8080/hello
```

Options: `-cp a:b.jar`, `-Xint` (no JIT), `-Xmx512m`, `-verbose:gc`.

## 📊 Benchmarks

![Benchmarks](docs/bench.svg)

Hello World, from launch to exit: about **4 ms** for mjvm, about **41 ms** for HotSpot.

<details>
<summary>In WebAssembly: the JIT makes it 2 to 19 times faster</summary>

| Milliseconds, Node.js | Interpreter | JIT |
|---|---|---|
| streams | 1117 | 77 |
| lambdas | 1046 | 56 |
| nbody | 1404 | 79 |
| fib(38) | 4683 | 325 |
| lcg % | 850 | 78 |
| mandelbrot | 864 | 86 |
| HashMap | 793 | 96 |
| matrices | 472 | 87 |
| sort | 972 | 247 |
| trees + GC | 407 | 116 |
| sieve | 1610 | 548 |
| strings | 954 | 487 |

</details>

One machine, Linux x86-64, one run, JIT warm-up included. Reproduce with `make bench`. HotSpot is far more complete, and pulls ahead on large, long-running programs.

## 🧠 How it works

```mermaid
flowchart LR
  A[.class / .jar] --> B[Register code]
  B --> C[Interpreter]
  C -- hot method --> D[x86-64 JIT]
  C -- hot method --> E[WebAssembly JIT]
  D -- rare case --> C
  E -- rare case --> C
```

**The trick:** Java call frames live on their own stack, never on the C stack. Even a method inlined by the JIT keeps the memory slots its frame would have had. So compiled code can bail out to the interpreter at *any* instruction, and switching threads is just switching a pointer.

| File | What it does |
|---|---|
| `src/class.c` | Loads classes, lays out fields, builds vtables |
| `src/translate.c` | Turns stack bytecode into register code; lambdas |
| `src/interp.c` | Interpreter, exceptions, green threads |
| `src/ir.h` | Inlining, shared by both JITs |
| `src/jit.c` | x86-64: liveness, graph coloring, machine code |
| `src/jit_wasm.c` | WebAssembly: one module per hot method |
| `src/heap.c` | Bump allocation, mark, lazy sweep |
| `src/zip.c` | DEFLATE, jars, embedded library |
| `lib/`, `lib-http/` | The Java library, in Java: collections, streams, concurrency, `BigInteger`, regex, files, sockets, `HttpServer` |

## 🧪 Testing

```bash
make test     # every test program must print exactly what HotSpot prints
make fuzz     # random Java programs: JIT vs interpreter vs HotSpot
make wasm     # WebAssembly build (pip install ziglang)
```

`WASM=1 python3 tests/fuzz.py 1 50` also fuzzes the WebAssembly JIT under Node.js.

## 🗺️ Roadmap

- [x] x86-64 JIT with inlining
- [x] WebAssembly JIT
- [x] `BigInteger`, `BigDecimal`, regex, files, HTTP server
- [ ] **Rewrite from C to Rust** (in progress on the `rust` branch)
- [ ] Step-by-step visualizer: bytecode, registers, heap and GC, live

## ⚠️ What it is not

A learning project, not a drop-in replacement for your production JVM.

- No bytecode verifier: do not run untrusted `.class` files.
- Green threads share one core: concurrency, not parallelism.
- Native JIT on Linux x86-64 only.
- No reflection, `java.time`, HTTPS or HTTP client. Text is always UTF-8.
- `TreeMap` sub-maps are copies, not views. Sockets are IPv4 and polled.
- No files or sockets in WebAssembly.

Code comments are in French. 🥖

## License

[MIT](LICENSE)
