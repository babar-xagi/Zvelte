#!/usr/bin/env bash
# Run from any directory. Keep all generated files under the ignored .work tree.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD"
src="$root/benchmark/secure"
lab="$root/benchmark/.work/fullstack"
work="$lab/ledger"
export REFLEX_USE_NPM=1 REFLEX_CHECK_LATEST_VERSION=false REFLEX_TELEMETRY_ENABLED=false
export REFLEX_DIR="$lab/.reflex-home" NEXT_TELEMETRY_DISABLED=1 CI=1
test -x /usr/bin/python3.14 || { echo 'This fixture uses /usr/bin/python3.14.' >&2; exit 1; }
cargo build --release --locked
mkdir -p "$work/next/app/api/rpc" "$work/reflex" "$work/zvelte" "$lab/reflexdemo"
cp examples/11-orders-api/{app.toml,app.zvelte,init_db.py,schema.sql} "$work/zvelte"
sed -i 's|executable = "python3"|executable = "/usr/bin/python3.14"|' "$work/zvelte/app.toml"
target/release/zvelte build "$work/zvelte"
cp "$src"/fixtures/reflex/{pyproject.toml,uv.lock} "$lab/reflexdemo/"
cp "$src/fixtures/reflex/rxconfig.py" "$work/reflex/"
(cd "$lab/reflexdemo" && uv sync --frozen --python /usr/bin/python3.14)
cp "$src"/fixtures/next/{package.json,package-lock.json} "$work/next/"
cp "$src"/fixtures/next/{layout.jsx,page.jsx} "$work/next/app/"
cp "$src/https.mjs" "$work/next/"
cp "$src/route.js" "$work/next/app/api/rpc/"
(cd "$work/next" && npm ci --no-fund --no-audit && node_modules/.bin/next build)
