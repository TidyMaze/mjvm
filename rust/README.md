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
| `translate`: bytecode to register code | C |
| `interp`: interpreter, threads | C |
| `jit`: x86-64 | C |
| `jit_wasm`: WebAssembly | C, not wired to the Rust build yet |

A step is accepted when all tests and the fuzzer match HotSpot and no benchmark is more than 10% slower than the C version.
