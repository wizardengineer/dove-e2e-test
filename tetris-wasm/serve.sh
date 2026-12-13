#!/usr/bin/env bash
# Serve the game locally. Usage: ./serve.sh [port]
set -euo pipefail
cd "$(dirname "$0")"

if [ ! -f www/pkg/tetris_wasm.js ]; then
    ./build.sh
fi

PORT="${1:-8080}"
echo "Serving on http://localhost:$PORT"
exec python3 -m http.server "$PORT" --directory www
