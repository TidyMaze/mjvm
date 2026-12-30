#!/bin/sh
# Runs small programs that use well-known libraries, and compares their output with HotSpot's.
# Usage: tests/apps.sh [binary] [options]. The jars come from Maven Central, once. MAVEN=url for a mirror.
cd "$(dirname "$0")/.."; command -v timeout >/dev/null || timeout() { shift; "$@"; } # not on macOS
export JAVA_TOOL_OPTIONS= _JAVA_OPTIONS=; B=${1:-out/mjvm}; [ $# -gt 0 ] && shift; J=out/jars; mkdir -p $J out/apps; CP=out/apps; ko=0
for a in org/antlr/antlr4-runtime/4.13.2 org/ow2/asm/asm/9.7.1 org/commonmark/commonmark/0.24.0 commons-codec/commons-codec/1.17.1 org/apache/commons/commons-csv/1.12.0 commons-io/commons-io/2.17.0 org/apache/commons/commons-lang3/3.17.0 org/apache/commons/commons-math3/3.6.1 com/google/code/gson/gson/2.11.0 org/json/json/20240303 org/jsoup/jsoup/1.18.1 org/luaj/luaj-jse/3.0.1 info/picocli/picocli/4.7.6 org/mozilla/rhino/1.7.15 com/fasterxml/jackson/core/jackson-core/2.18.1 com/fasterxml/jackson/core/jackson-databind/2.18.1 com/fasterxml/jackson/core/jackson-annotations/2.18.1 org/yaml/snakeyaml/2.3 org/clojure/clojure/1.12.0 org/clojure/spec.alpha/0.5.238 org/clojure/core.specs.alpha/0.4.74 org/scala-lang/scala-library/2.13.15 org/scala-lang/scala-reflect/2.13.15 org/scala-lang/scala-compiler/2.13.15; do
  v=${a##*/}; p=${a%/*}; f=${p##*/}-$v.jar; [ -s $J/$f ] || curl -sSfL --retry 6 --retry-delay 5 -o $J/$f ${MAVEN:-https://repo1.maven.org/maven2}/$a/$f || { rm -f $J/$f; echo "cannot download $f"; exit 2; }; CP=$CP:$J/$f; done
javac -nowarn -proc:none -Xlint:none -cp $CP -d out/apps tests/apps/*.java 2>/dev/null || { echo 'javac failed'; exit 2; }
[ out/apps/TScala.class -nt tests/apps/TScala.scala ] || java -cp $CP scala.tools.nsc.Main -usejavacp -d out/apps tests/apps/TScala.scala || exit 2
for f in tests/apps/T*; do n=${f##*/}; n=${n%.*}; java -Dstdout.encoding=UTF-8 -Duser.timezone=UTC -Duser.language=en -Duser.country=US -cp $CP $n > out/apps/$n.ref 2>/dev/null
  timeout 60 $B "$@" -cp $CP $n > out/apps/$n.out 2> out/apps/$n.err; r=$?; if [ -s out/apps/$n.ref ] && cmp -s out/apps/$n.ref out/apps/$n.out; then echo "ok   $n"; else echo "KO   $n (code $r)"; ko=1; fi; done; exit $ko
