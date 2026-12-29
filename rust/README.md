# mjvm in Rust: port in progress

The native x86-64 VM is pure Rust, with the same architecture as the C version. The WebAssembly build is next, and still uses the C files.

```bash
make rust        # needs cargo and a JDK 21
make test-rust
MJVM=rust/target/release/mjvm make fuzz
```

| Part | Status |
|---|---|
| `zip`: jars, embedded library | Rust, no `unsafe` beyond global state |
| `class`: loading, linking, strings | Rust, class files read with bounds checks |
| `heap`: allocator and GC | Rust, `unsafe` by nature |
| `native`: native methods, files, sockets | Rust |
| `main`: command line | Rust |
| `translate`: bytecode to register code, lambdas | Rust, building code is safe, reading classes is not |
| `interp`, `thread`: interpreter, green threads | Rust, `unsafe` by nature |
| `ir`: inlining, shared by both compilers | Rust |
| `asm`: x86-64 encoder | Rust, safe: every write is bounds checked |
| `jit`, `jit_x64`: x86-64 compiler | Rust. Compiling is mostly safe, running the result is `unsafe` by nature |
| `jit_wasm`: WebAssembly | C, not wired to the Rust build yet |

A step is accepted when all tests and the fuzzer match HotSpot and no benchmark is more than 10% slower than the C version.

The interpreter is one big `match` in a loop. Two LLVM options in `.cargo/config.toml` give each handler its own dispatch jump, like computed goto in C. If you set `RUSTFLAGS` yourself, copy them, or `-Xint` gets up to 80% slower.

`-verbose:jit` lists compiled methods.
