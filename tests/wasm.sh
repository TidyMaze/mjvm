#!/bin/sh
# Runs the tests under Node.js, against HotSpot's output (tests/run.sh first). NOJIT=1 turns the JIT off.
cd "$(dirname "$0")/.."; export JAVA_TOOL_OPTIONS= _JAVA_OPTIONS=; ko=0
java tools/Pack.java out/t out/t.bin 2>/dev/null
for f in tests/*.java; do n=$(basename $f .java); [ $n = Io ] && continue # no files in a page
  DEBUG=1 timeout 100 node web/node.js out/t.bin $n > out/$n.w 2> out/$n.werr; r=$?
  # A module the engine rejects would only be slow: [jit] lines report it.
  if cmp -s out/$n.ref out/$n.w && ! grep -q '^\[jit\]' out/$n.werr; then echo "ok   $n"; else echo "KO   $n (code $r)"; ko=1; fi; done; exit $ko
