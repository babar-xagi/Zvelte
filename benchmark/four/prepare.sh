#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .work/four
cp -r four/. .work/four/
cd .work/four
source ./env
mkdir -p reflexdemo/reflexdemo zig ledger/{zig,zvelte,reflex,next/app/api/rpc}
cp zvelte/app.* zig/
sed -i 's/4711/4715/g' zig/app.toml
cp rxconfig.py reflexdemo/
touch reflexdemo/reflexdemo/__init__.py
cp rxapp.py reflexdemo/reflexdemo/reflexdemo.py
cp ../../secure/fixtures/reflex/rxconfig.py ledger/reflex/
cp ../../secure/fixtures/next/package*.json ledger/next/
cp ../../secure/fixtures/next/*.jsx ledger/next/app/
cp ../../secure/https.mjs ledger/next/
cp ../../secure/route.js ledger/next/app/api/rpc/
for f in zig zvelte; do
 cp ../../../examples/11-orders-api/{app.zvelte,app.toml,schema.sql,init_db.py} "ledger/$f/"
 sed -i 's|executable = "python3"|executable = "/usr/bin/python3.14"|' "ledger/$f/app.toml"
done
(cd nextdemo && npm ci --no-fund --no-audit)
(cd ledger/next && npm ci --no-fund --no-audit && node_modules/.bin/next build)
(cd reflexdemo && uv sync --frozen --python /usr/bin/python3.14 && .venv/bin/reflex export --frontend-only --no-zip)
