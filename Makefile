# Prérequis : gcc et un JDK 21 (javac). WASM : pip install ziglang
CC = gcc
CFLAGS = -O2 -fwrapv -fno-strict-aliasing
export JAVA_TOOL_OPTIONS =
LIB := $(shell find lib -name '*.java')
HTTP := $(shell find lib-http -name '*.java')

out/mjvm: src/*.c src/jvm.h out/lib.c
	$(CC) $(CFLAGS) -no-pie -s src/*.c out/lib.c -lm -o $@
out/lib.c: $(LIB) $(HTTP) tools/Pack.java
	rm -rf out/lib; mkdir -p out/lib
	@javac -nowarn -Xlint:none -g:none -XDstringConcat=inline --patch-module java.base=lib -d out/lib $(LIB)
	@javac -nowarn -Xlint:none -g:none -XDstringConcat=inline --add-modules jdk.httpserver --patch-module java.base=out/lib --patch-module jdk.httpserver=lib-http -d out/lib $(HTTP)
	java tools/Pack.java out/lib $@
out/mjvm.wasm: src/*.c src/jvm.h out/lib.c
	python3 -m ziglang cc -target wasm32-wasi -mexec-model=reactor -O3 -s -fwrapv -fno-strict-aliasing -Wl,--export=vm_alloc,--export=vm_start,--export=vm_step,--export=vm_gcs,--export-table,--growable-table,--stack,1048576 src/*.c out/lib.c -o $@
wasm: out/mjvm.wasm
# Rust port in progress: see rust/README.md
out/lib.bin: out/lib.c
	java tools/Pack.java out/lib $@
rust: out/lib.bin
	cd rust && cargo build --release
test-rust: rust
	tests/run.sh rust/target/release/mjvm && tests/run.sh rust/target/release/mjvm -Xint
test: out/mjvm
	tests/run.sh out/mjvm && tests/run.sh out/mjvm -Xint
fuzz: out/mjvm
	python3 tests/fuzz.py 1 100
bench: out/mjvm
	bench/run.sh
clean:
	rm -rf out
.PHONY: rust test-rust wasm test fuzz bench clean
