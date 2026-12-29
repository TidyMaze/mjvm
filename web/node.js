// node web/node.js archive.bin Classe
const fs = require('fs'), mjvm = require('./mjvm.js');
mjvm(fs.readFileSync(__dirname + '/../out/mjvm.wasm')).then(run => run(fs.readFileSync(process.argv[2]), process.argv[3], { out: s => process.stdout.write(s), err: s => process.stderr.write(s), done: c => { process.exitCode = c; } }));
