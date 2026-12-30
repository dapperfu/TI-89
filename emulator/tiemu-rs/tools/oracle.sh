#!/bin/sh
# Compare every opcode with TiEmu's CPU, in parallel. Usage: ./tools-oracle.sh [trials]
set -e
cd "$(dirname "$0")/.."
bin=$(cargo test --release -p m68k-oracle --no-run 2>&1 | sed -n 's/.*tests\/diff.rs (\(.*\)).*/\1/p')
out=$(mktemp -d)
pids=""
for i in 0 1 2 3 4 5; do
    ORACLE_SHARD=$i/6 ORACLE_TRIALS=${1:-60} ORACLE_VERBOSE=1 "$bin" --nocapture >"$out/$i" 2>&1 &
    pids="$pids $!"
done
status=0
for p in $pids; do wait "$p" || status=1; done
grep -h -A20 'mismatches' "$out"/* | grep -v '^UAE\|^$\|^test\|^--' | cut -c1-200
rm -r "$out"
exit $status
