<div align="center">

# ☕ mjvm

**A whole JVM in about 1 MB. JIT included, all your cores too.**

Written from scratch in Rust. Runs modern Java 21 on x86-64, on ARM64, and in your browser.

**[▶ Try it in your browser](https://tidymaze.github.io/mjvm/)** · **[⬇ Download](https://github.com/TidyMaze/mjvm/releases/latest)**

[![CI](https://github.com/TidyMaze/mjvm/actions/workflows/ci.yml/badge.svg)](https://github.com/TidyMaze/mjvm/actions/workflows/ci.yml)
![Java 21](https://img.shields.io/badge/Java-21-ff5a36)
![Rust](https://img.shields.io/badge/Rust-~9k_lines-dea584)
![Dependencies](https://img.shields.io/badge/dependencies-3_small_crates-2ea043)
![WebAssembly](https://img.shields.io/badge/WebAssembly-with_JIT-654ff0)
![License](https://img.shields.io/badge/license-MIT-lightgrey)

</div>

```console
$ javac Hello.java
$ out/mjvm -cp . Hello       # starts, runs and exits in about 3 ms
Hello!
```

- ⚡ **Fast.** Three JITs, x86-64, ARM64 and WebAssembly, with inlining and polymorphic inline caches. The native ones do not even create small objects that never leave a method. Beats HotSpot on some benchmarks, loses on others. All numbers are below.
- 🪶 **Tiny.** One 1.31 MB binary holds the VM, the JIT, the GC and the Java library.
- 🆕 **Modern Java.** Records, sealed types, pattern matching, lambdas, streams, `CompletableFuture`.
- 🧵 **All your cores.** Java threads are light, and spread over every core: 50,000 Cats Effect fibers finish in 0.36 s on two cores, 0.62 s on HotSpot.
- 📦 **Real libraries.** Jackson, jsoup, picocli, ANTLR and more run unmodified, straight from Maven Central. So do Scala programs, and Clojure with its compiler.
- 🌍 **Runs in the browser.** The VM compiles your hot Java methods to WebAssembly on the fly.
- 🦀 **Rust.** Class files, jars and generated code are written and read with bounds checks. `unsafe` is for what a JVM cannot avoid: raw objects, frames, and running that code.
- 🔬 **Checked against the real thing.** Hundreds of random Java programs, output compared with HotSpot.

## 🚀 Quick start

Prebuilt binaries for Linux (x86-64, ARM64) and macOS (ARM64) are on the [releases page](https://github.com/TidyMaze/mjvm/releases/latest). Or build it:

```bash
git clone https://github.com/TidyMaze/mjvm && cd mjvm
make                                  # needs cargo and a JDK 21 (for javac)

out/mjvm -cp . MyProg                 # a class
out/mjvm -jar app.jar                 # a jar
```

An HTTP server, in one file:

```bash
mkdir -p out/e && javac -d out/e examples/Serveur.java
out/mjvm -cp out/e Serveur 8080
curl localhost:8080/hello
```

Options: `-cp a:b.jar`, `-Xint` (no JIT), `-Xmx512m`, `-XX:ActiveProcessorCount=N`, `-verbose:gc`, `-verbose:jit`.

## 📊 Benchmarks

![Benchmarks](docs/bench.svg)

Hello World, from launch to exit: about **3 ms** for mjvm, about **45 ms** for HotSpot.

<details>
<summary>On ARM64: the JIT makes it 5 to 35 times faster</summary>

| Milliseconds, GitHub's ARM runner | Interpreter | JIT | HotSpot |
|---|---|---|---|
| lambdas | 777 | 65 | 146 |
| HashMap | 546 | 50 | 87 |
| sort | 726 | 135 | 188 |
| trees + GC | 326 | 63 | 78 |
| strings | 696 | 53 | 54 |
| sieve | 1379 | 163 | 164 |
| nbody | 1133 | 107 | 105 |
| mandelbrot | 773 | 111 | 78 |
| matrices | 416 | 61 | 36 |
| fib(38) | 1750 | 187 | 100 |
| lcg % | 692 | 81 | 39 |
| streams | 382 | 11 | 10 |

One run each, in the CI.

</details>

<details>
<summary>In WebAssembly: the JIT makes it 1.5 to 20 times faster</summary>

| Milliseconds, Node.js | Interpreter | JIT |
|---|---|---|
| lambdas | 1169 | 58 |
| fib(38) | 4137 | 336 |
| streams | 357 | 18 |
| nbody | 1121 | 98 |
| lcg % | 723 | 80 |
| mandelbrot | 751 | 87 |
| HashMap | 687 | 91 |
| matrices | 440 | 66 |
| sort | 861 | 238 |
| trees + GC | 362 | 112 |
| sieve | 1392 | 666 |
| strings | 840 | 551 |

</details>

On two cores, two threads do twice the arithmetic of one thread in 8% more time.

One machine, Linux x86-64, median of 5 runs, JIT warm-up included. Reproduce with `make bench`. HotSpot is far more complete, and pulls ahead on large, long-running programs.

## 📦 Real programs

Reflection, annotations, dynamic proxies, method handles and `java.time` are there, so existing jars work as they are. A small program using each of these prints the same thing as on HotSpot, and CI checks it at every push:

| | |
|---|---|
| **Parsers** | Jackson, Gson, org.json, SnakeYAML, jsoup, ANTLR, commonmark, Commons CSV |
| **Languages** | Scala 2.13 and 3 (with Cats, Cats Effect and fs2), Clojure (`eval` included), Rhino (JavaScript), LuaJ (Lua) |
| **Tools** | ASM, picocli, Commons Lang, Commons Math, Commons Codec |

This covers what those programs use, not every feature of every library.

## 🧠 How it works

```mermaid
flowchart LR
  A[.class / .jar] --> B[Register code]
  B --> C[Interpreter]
  C -- hot method --> D[x86-64 JIT]
  C -- hot method --> F[ARM64 JIT]
  C -- hot method --> E[WebAssembly JIT]
  D -- rare case --> C
  F -- rare case --> C
  E -- rare case --> C
```

**The trick:** Java call frames live on their own stack, never on the native stack. Even a method inlined by the JIT keeps the memory slots its frame would have had. So compiled code can bail out to the interpreter at *any* instruction, and switching threads is just switching a pointer.

**On several cores:** one system thread per core takes Java threads from a common list and runs them. Each has its own allocation area. Loading classes, compiling and scheduling share one lock; monitors and atomics are single instructions when nobody competes. The collector stops everyone. As long as a program has one thread, none of this costs anything.

| File | What it does |
|---|---|
| `src/class.rs` | Loads classes, lays out fields, builds vtables |
| `src/translate.rs` | Turns stack bytecode into register code; lambdas |
| `src/interp.rs`, `thread.rs` | Interpreter, exceptions; light threads, monitors |
| `src/cores.rs` | Running Java threads on every core, stopping them all for a collection |
| `src/ir.rs` | Inlining, shared by all JITs |
| `src/scalar.rs` | Escape analysis: turns fields of short-lived objects into registers, and rebuilds the objects if compiled code stops |
| `src/regalloc.rs` | Liveness and register allocation by graph coloring |
| `src/jit_x64.rs`, `asm_x64.rs` | x86-64 compiler; instruction encoder |
| `src/jit_arm64.rs`, `asm_arm64.rs` | ARM64 compiler; instruction encoder |
| `src/jit_wasm.rs` | WebAssembly: one module per hot method |
| `src/heap.rs` | Bump allocation, mark, lazy sweep |
| `src/bridge.rs` | Classes generated for calls to method handles |
| `src/native.rs`, `io.rs` | Native methods; files and sockets |
| `src/zip.rs` | Jars, embedded library |
| `src/cli.rs`, `web.rs` | Command line; functions the page calls |
| `lib/`, `lib-ext/` | The Java library, in Java (`java.base`, then parts of other modules): collections, streams, concurrency, reflection, `java.time`, `BigInteger`, regex, files, sockets, `HttpServer` |

## 🧪 Testing

```bash
make test        # every test program must print exactly what HotSpot prints
make test-apps   # programs using real libraries, downloaded from Maven Central
make stress      # threads on 1 to 8 cores, again and again
make fuzz        # random Java programs: JIT vs interpreter vs HotSpot
make test-wasm   # in WebAssembly: needs Node.js, and rustup target add wasm32-wasip1
make site        # demo page, in out/site
```

`WASM=1 python3 tests/fuzz.py 1 50` also fuzzes the WebAssembly JIT under Node.js (after `make wasm`).

## 🗺️ Roadmap

- [x] x86-64 JIT with inlining
- [x] Escape analysis
- [x] Streams that never box numbers
- [x] ARM64 JIT
- [x] WebAssembly JIT
- [x] `BigInteger`, `BigDecimal`, regex, files, HTTP server
- [x] Threads on several cores
- [x] Reflection, method handles, `java.time`, real-world libraries
- [x] Rewritten from C to Rust, at about the same speed

## ⚠️ What it is not

A learning project, not a drop-in replacement for your production JVM.

- No bytecode verifier: do not run untrusted `.class` files.
- The collector uses one core, and parallel streams run in order on one thread. In WebAssembly, threads share one core.
- Native JITs for x86-64 and ARM64, tested on Linux and on macOS (Apple silicon).
- No JDBC, serialization, HTTPS, HTTP client or subprocesses. `invokedynamic` covers what javac and scalac emit, not custom bootstrap methods.
- Time zones: UTC and fixed offsets. Dates and numbers are formatted in English.
- Weak and soft references are never cleared. Class loaders share one namespace.
- `TreeMap` sub-maps are copies, not views. Sockets are IPv4 and polled.
- No files or sockets in WebAssembly.

Comments in the Java library are in French. 🥖

<details>
<summary>Building with your own <code>RUSTFLAGS</code>?</summary>

They replace those of `.cargo/config.toml`. Copy these, or the interpreter gets up to 80% slower: LLVM options there give each instruction handler its own dispatch jump, like computed goto in C.

</details>

## License

[MIT](LICENSE)
