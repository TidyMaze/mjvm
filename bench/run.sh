#!/bin/sh
# mjvm (JIT) | mjvm -Xint | HotSpot | HotSpot -Xint
cd "$(dirname "$0")/.."; export JAVA_TOOL_OPTIONS= _JAVA_OPTIONS=; javac -nowarn -d out/b bench/Bench.java 2>/dev/null
timeout 60 out/mjvm -cp out/b Bench 2>out/b1 >out/o1; out/mjvm -Xint -cp out/b Bench 2>out/b2 >out/o2; java -cp out/b Bench 2>out/b3 >out/o3; java -Xint -cp out/b Bench 2>out/b4 >out/o4
grep -v Picked out/b3 >out/b3f; grep -v Picked out/b4 > out/b4f; cmp out/o1 out/o3 && cmp out/o2 out/o3 && echo "résultats identiques"
echo "test              mjvm    -Xint  HotSpot  HotSpot -Xint"; paste out/b1 out/b2 out/b3f out/b4f | awk '{n=$1; o=0; if($2!~/^[0-9]+$/){n=n" "$2;o=1} printf "%-12s %8s %8s %8s %8s\n",n,$(2+o),$(5+2*o),$(8+3*o),$(11+4*o)}'
