#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.work/four"
source ./env
rust=../../../target/release/zvelte
zig=../../../zigsrc/zig-out/bin/zvelte
"$rust" build ledger/zvelte
"$zig" build ledger/zig
cmp ledger/{zvelte,zig}/dist/worker.py
sha256sum "$rust" "$zig" ledger/{zvelte,zig}/dist/worker.py >ledger/binaries.sha256
for phase in check soak peak; do
  /usr/bin/python3.14 load.py "$phase" >"ledger/$phase.log" 2>&1
  tail -4 "ledger/$phase.log"
done
