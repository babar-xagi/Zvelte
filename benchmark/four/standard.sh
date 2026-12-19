#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.work/four"
source ./env
python3 bench.py env
python3 bench.py build zgrn 6
node live.mjs z
node live.mjs g
python3 web.py zgrn 9
python3 bench.py api zgrn 6
python3 memo.py
python3 prod.py
python3 scaling.py
python3 analyse.py >stats.txt
echo "All measurements complete"
