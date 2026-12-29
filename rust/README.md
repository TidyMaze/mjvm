# mjvm in Rust: port in progress

Same architecture as the C version, moved file by file. The C files that are left are linked in by `build.rs`, so the VM works, and is tested, after every step.

```bash
make rust        # needs cargo on top of the usual gcc and JDK 21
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
| `jit`: x86-64 | when to compile and how to enter: Rust. The compiler: C |
| `jit_wasm`: WebAssembly | C, not wired to the Rust build yet |

A step is accepted when all tests and the fuzzer match HotSpot and no benchmark is more than 10% slower than the C version.

The interpreter is one big `match` in a loop. Two LLVM options in `.cargo/config.toml` give each handler its own dispatch jump, like computed goto in C. If you set `RUSTFLAGS` yourself, copy them, or `-Xint` gets up to 80% slower.
