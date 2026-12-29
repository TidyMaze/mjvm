// Transitional: the parts not ported yet are still compiled from ../src (C).
fn main() {
    let c = ["../src/translate.c", "../src/interp.c", "../src/jit.c", "c/shim.c"];
    cc::Build::new()
        .files(c)
        .include("../src")
        .opt_level(2)
        .pic(false)
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .warnings(false)
        .compile("mjvm_c");
    for f in c.iter().chain(&["../src/jvm.h", "../src/ir.h", "../out/lib.bin"]) {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rustc-link-lib=m");
    // The JIT emits shorter code when VM addresses fit in 32 bits.
    println!("cargo:rustc-link-arg=-no-pie");
    println!("cargo:rustc-link-lib=c");
}
