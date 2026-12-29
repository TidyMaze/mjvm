// Charge mjvm.wasm. run(archive, classe, {out, err, done}) : exécute par tranches, la page reste fluide.
async function mjvm(bytes) {
  const mod = await WebAssembly.compile(bytes);
  return function run(archive, cls, cb) {
    let mem, stop = false; const td = new TextDecoder(), te = new TextDecoder(), v = () => new DataView(mem.buffer);
    class Exit { constructor(c) { this.c = c; } }
    const wasi = new Proxy({
      clock_time_get(id, _p, ptr) { v().setBigUint64(ptr, BigInt(Math.round((id === 0 ? Date.now() : performance.now()) * 1e6)), true); return 0; },
      proc_exit(c) { throw new Exit(c); },
      fd_write(fd, iov, n, ret) { let t = 0; for (let i = 0; i < n; i++) { const p = v().getUint32(iov + 8 * i, true), l = v().getUint32(iov + 8 * i + 4, true); cb.err(te.decode(new Uint8Array(mem.buffer, p, l), { stream: true })); t += l; } v().setUint32(ret, t, true); return 0; },
    }, { get: (o, k) => o[k] || (() => 8) });
    const env = { out(fd, p, n) { const s = (fd === 1 ? td : te).decode(new Uint8Array(mem.buffer, p, n), { stream: true }); (fd === 1 ? cb.out : cb.err)(s); } };
    (async () => {
      let ex, code = 0;
      try {
        ex = (await WebAssembly.instantiate(mod, { wasi_snapshot_preview1: wasi, env })).exports; mem = ex.memory; ex._initialize();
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
