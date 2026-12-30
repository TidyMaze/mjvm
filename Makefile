# Needs cargo and a JDK 21 (javac). `make wasm` also needs: rustup target add wasm32-wasip1
export JAVA_TOOL_OPTIONS =
LIB := $(shell find lib -name '*.java')
EXT := $(shell find lib-ext -name '*.java')
RUST := $(wildcard src/*.rs) Cargo.toml Cargo.lock .cargo/config.toml

out/mjvm: $(RUST) out/lib.bin
	cargo build --release
	cp target/release/mjvm $@
# For Linux, without any dependency. Needs: rustup target add $(TARGET). TARGET=aarch64-unknown-linux-musl for ARM.
TARGET ?= $(shell uname -m)-unknown-linux-musl
static: out/lib.bin
	cargo build --release --target $(TARGET)
	cp target/$(TARGET)/release/mjvm out/mjvm-static
# The Java library, embedded in the binary
out/lib.bin: $(LIB) $(EXT) tools/Pack.java tools/startup.txt
	rm -rf out/lib; mkdir -p out/lib
	@javac -nowarn -Xlint:none -g:none -XDstringConcat=inline --patch-module java.base=lib -d out/lib $(LIB)
	@for m in lib-ext/*; do n=$${m#*/}; javac -nowarn -Xlint:none -g:none -XDstringConcat=inline --add-modules $$n --patch-module java.base=out/lib --patch-module $$n=$$m -d out/lib $$(find $$m -name '*.java') || exit 1; done
	java tools/Pack.java out/lib $@ tools/startup.txt
out/mjvm.wasm: $(RUST) out/lib.bin
	cargo build --release --target wasm32-wasip1
	cp target/wasm32-wasip1/release/mjvm.wasm $@
wasm: out/mjvm.wasm
# Demo page: open out/site/index.html
site: out/mjvm.wasm
	mkdir -p out/demos; javac -nowarn -d out/demos web/demos/*.java
	java tools/Pack.java out/demos out/demos.bin
	python3 tools/site.py
test: out/mjvm
	cargo test --release
	tests/run.sh out/mjvm && tests/run.sh out/mjvm -Xint
test-apps: out/mjvm
	tests/apps.sh out/mjvm
test-wasm: test out/mjvm.wasm
	tests/wasm.sh
# Races between cores
stress: test
	tests/stress.sh
fuzz: out/mjvm
	python3 tests/fuzz.py 1 100
bench: out/mjvm
	bench/run.sh
clean:
	rm -rf out target
.PHONY: static wasm site test test-apps test-wasm stress fuzz bench clean
