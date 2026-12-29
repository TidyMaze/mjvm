// Loads mjvm.wasm. run(archive, class, {out, err, done}) runs Java in slices, so that the page stays responsive.
async function mjvm(bytes) {
  const mod = await WebAssembly.compile(bytes);
  return function run(archive, cls, cb) {
    let mem, stop = false; const td = new TextDecoder(), te = new TextDecoder(), v = () => new DataView(mem.buffer);
    class Exit { constructor(c) { this.c = c; } }
    const wasi = new Proxy({
      clock_time_get(id, _p, ptr) { v().setBigUint64(ptr, BigInt(Math.round((id === 0 ? Date.now() : performance.now()) * 1e6)), true); return 0; },
      environ_sizes_get(n, size) { v().setUint32(n, 0, true); v().setUint32(size, 0, true); return 0; },
      environ_get() { return 0; },
      random_get(p, n) { crypto.getRandomValues(new Uint8Array(mem.buffer, p, n)); return 0; },
      proc_exit(c) { throw new Exit(c); },
      fd_write(fd, iov, n, ret) { let t = 0; for (let i = 0; i < n; i++) { const p = v().getUint32(iov + 8 * i, true), l = v().getUint32(iov + 8 * i + 4, true); cb.err(te.decode(new Uint8Array(mem.buffer, p, l), { stream: true })); t += l; } v().setUint32(ret, t, true); return 0; },
    }, { get: (o, k) => o[k] || (() => 8) });
    const env = { jit(p, n) { // a compiled method: instantiate its module, and put its function in the table of the VM
      if (run.max !== undefined && run.compiled >= run.max) return 0; try { const i = new WebAssembly.Instance(new WebAssembly.Module(new Uint8Array(mem.buffer, p, n)), { e: { m: ex.memory, t: ex.__indirect_function_table, s: ex.jslow, i: ex.jmiss, k: ex.jtick } }), t = ex.__indirect_function_table, k = t.grow(1); t.set(k, i.exports.f); run.compiled++; return k; }
      catch (e) { if (run.debug) cb.err('[jit] ' + e + '\n'); return 0; } },
      out(fd, p, n) { const s = (fd === 1 ? td : te).decode(new Uint8Array(mem.buffer, p, n), { stream: true }); (fd === 1 ? cb.out : cb.err)(s); } };
    let ex; (async () => {
      let code = 0; run.compiled = 0;
      try {
        ex = (await WebAssembly.instantiate(mod, { wasi_snapshot_preview1: wasi, env })).exports; mem = ex.memory; ex._start(); ex.vm_jit(cb.nojit ? 0 : 1); if (cb.trace) ex.vm_trace(2);
        const a = ex.vm_alloc(archive.length); new Uint8Array(mem.buffer, a, archive.length).set(archive);
        const n = new TextEncoder().encode(cls + '\0'), c = ex.vm_alloc(n.length); new Uint8Array(mem.buffer, c, n.length).set(n);
        if (ex.vm_start(a, archive.length, c)) return cb.done(1, ex);
        for (let r; !stop && (r = ex.vm_step(30));) { if (r === -2) { cb.err('interblocage : tous les threads attendent\n'); code = 3; break; } await new Promise(k => setTimeout(k, r > 0 ? Math.min(r, 1000) : 0)); }
      } catch (e) { if (e instanceof Exit) code = e.c; else { cb.err('\n' + e + '\n'); code = 1; } }
      cb.done(stop ? 130 : code, ex);
    })();
    return () => { stop = true; };
  };
}
if (typeof module !== 'undefined') module.exports = mjvm;
