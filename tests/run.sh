#!/bin/sh
# Compare chaque test avec HotSpot. usage : tests/run.sh [binaire] [options]
cd "$(dirname "$0")/.."; export JAVA_TOOL_OPTIONS= _JAVA_OPTIONS=; B=${1:-out/mjvm}; shift; mkdir -p out/t; javac -nowarn -Xlint:none -d out/t tests/*.java 2>/dev/null || { echo 'échec javac'; exit 2; }; ko=0
for f in tests/*.java; do n=$(basename $f .java); [ -f out/$n.ref ] && [ out/$n.ref -nt $f ] || java -Dstdout.encoding=UTF-8 -Xmx400m -cp out/t $n > out/$n.ref 2>/dev/null
  timeout 20 $B "$@" -Xmx400m -cp out/t $n > out/$n.out 2> out/$n.err; r=$?; if [ -s out/$n.ref ] && cmp -s out/$n.ref out/$n.out; then echo "ok   $n"; else echo "KO   $n (code $r)"; ko=1; fi; done; exit $ko
