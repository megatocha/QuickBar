#!/bin/bash
# Reads the real devices, players and settings of this computer. Changes nothing. Every check is a process of its own.
set -e
cargo test --lib --no-run 2> target/build.txt || { cat target/build.txt; exit 1; }
exe=$(grep -oE 'target[^)]*\.exe' target/build.txt | tail -1 | tr '\\' '/')
for m in audio battery bluetooth exe layouts media network screens switches tray; do
    (timeout 25 "$exe" --ignored --nocapture --exact "$m::tests::live" > "target/live-$m.txt" 2>&1) &
done
wait || true
for m in audio battery bluetooth exe layouts media network screens switches tray; do
    echo "== $m"
    grep -vE '^$|^running|filtered out|^ +id:' "target/live-$m.txt"
done
