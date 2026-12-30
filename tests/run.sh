#!/bin/sh
# Compares the output of each test with HotSpot's. Usage: tests/run.sh [binary] [options]
cd "$(dirname "$0")/.."; command -v timeout >/dev/null || timeout() { shift; "$@"; } # not on macOS
export JAVA_TOOL_OPTIONS= _JAVA_OPTIONS=; B=${1:-out/mjvm}; [ $# -gt 0 ] && shift; mkdir -p out/t; javac -nowarn -Xlint:none -d out/t tests/*.java 2>/dev/null || { echo 'javac failed'; exit 2; }; ko=0
for f in tests/*.java; do n=$(basename $f .java); [ -f out/$n.ref ] && [ out/$n.ref -nt $f ] || java -Dstdout.encoding=UTF-8 -Duser.timezone=UTC -Duser.language=en -Duser.country=US -Xmx400m -cp out/t $n > out/$n.ref 2>/dev/null
  timeout 60 $B "$@" -Xmx400m -cp out/t $n > out/$n.out 2> out/$n.err; r=$?; if [ -s out/$n.ref ] && cmp -s out/$n.ref out/$n.out; then echo "ok   $n"; else echo "KO   $n (code $r)"; ko=1; fi; done; exit $ko
