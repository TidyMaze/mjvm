#!/bin/sh
# Threads on several cores, again and again: a race rarely shows the first time.
# Run tests/run.sh first. Usage: tests/stress.sh [binary] [times]
cd "$(dirname "$0")/.."; B=${1:-out/mjvm}; ko=0
for i in $(seq "${2:-10}"); do for cores in 1 2 4 8; do for mode in "" -Xint; do
  $B -XX:ActiveProcessorCount=$cores $mode -cp out/t Cores > out/Cores.out 2> out/Cores.err || { echo "exit code $?"; ko=1; }
  cmp out/Cores.ref out/Cores.out || { echo "KO: $cores cores $mode, run $i"; head -5 out/Cores.err; ko=1; }
done; done; done; [ $ko = 0 ] && echo "stress: ok"; exit $ko
