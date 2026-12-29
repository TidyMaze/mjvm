// node web/node.js archive.bin Classe
const fs = require('fs'), mjvm = require('./mjvm.js');
mjvm(fs.readFileSync(process.env.MJVM_WASM || __dirname + '/../out/mjvm.wasm')).then(run => { run.debug = process.env.DEBUG; if (process.env.MAXJIT) run.max = +process.env.MAXJIT; run(fs.readFileSync(process.argv[2]), process.argv[3], { out: s => process.stdout.write(s), err: s => process.stderr.write(s), nojit: process.env.NOJIT, trace: process.env.TRACE, done: c => { process.exitCode = c; } }); });
