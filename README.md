# mjvm: a compact JVM written from scratch

About 1,500 (dense) lines of C with no dependencies beyond libc. A single small binary, with the compressed Java library embedded.

    make                                  # builds out/mjvm
    javac MyProg.java
    out/mjvm -cp . MyProg
    out/mjvm -jar app.jar

Requirements: gcc and a JDK 21 (`javac` compiles the bundled library). The WebAssembly build also needs `pip install ziglang`.

Options: `-cp a:b.jar`, `-Xint` (no JIT), `-Xmx512m`, `-verbose:gc`.
Other targets: `make test`, `make fuzz`, `make bench`, `make wasm`.

A small HTTP server to try: `examples/Serveur.java`.

## How it works

| File | Role |
|---|---|
| `src/class.c` | reads .class files, lays out fields, builds vtables |
| `src/translate.c` | stack bytecode to register code; lambdas |
| `src/interp.c` | interpreter, exceptions, green threads |
| `src/jit.c` | x86-64 machine code: liveness, register coloring, inlining of small methods |
| `src/heap.c` | heap and garbage collector (mark, lazy sweep) |
| `src/zip.c` | DEFLATE, .jar files, embedded library |
| `src/native.c` | native methods |
| `lib/` | java.lang, java.util (streams, concurrent, regex), java.math, java.io, java.nio.file, java.net |
| `lib-http/` | com.sun.net.httpserver |

Key idea: Java call frames live on their own stack, never on the C stack.
The JIT can therefore hand control back to the interpreter at any instruction, and switching threads is just switching a pointer.

## Performance

Milliseconds, `make bench`, Linux x86-64, compared with HotSpot (Java 21):

| Test | mjvm | HotSpot |
|---|---|---|
| fib(38) | 147 | 122 |
| sieve | 152 | 129 |
| nbody | 53 | 57 |
| mandelbrot | 79 | 75 |
| matrices | 39 | 26 |
| lcg % | 63 | 42 |
| trees/GC | 69 | 72 |
| HashMap | 38 | 53 |
| strings | 49 | 62 |
| lambdas | 40 | 97 |
| sort | 171 | 211 |
| streams | 40 | 10 |

One machine, warm-up included for both JITs: an order of magnitude, not a verdict.

## Testing

`make test` compares the output of each test program with HotSpot, with and without the JIT.
`make fuzz` generates random Java programs and compares JIT, interpreter and HotSpot.

## Limitations

- JIT: Linux x86-64 only. Everywhere else, including WebAssembly, only the interpreter runs.
- Green threads: they take turns on a single core, so there is no parallel computation.
- Reduced library: no reflection, no java.time, no HTTPS or HTTP client. All text is treated as UTF-8.
- Sockets are IPv4 and polled (about 1 ms of latency when idle). Files and sockets are not available in WebAssembly.
- Regex: common syntax, backtracking engine; no possessive edge cases or Unicode scripts guaranteed.
- `TreeMap.headMap/tailMap/subMap` return copies, not views.
- No bytecode verifier: do not run untrusted .class files.

Code comments are in French.

## License

MIT, see `LICENSE`.
