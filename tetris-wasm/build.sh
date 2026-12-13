#!/usr/bin/env bash
# Build the WebAssembly module and generate the JS bindings in www/pkg.
set -euo pipefail
cd "$(dirname "$0")"

# Pick up a rustup/cargo install that is not on the default PATH.
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

if ! command -v wasm-bindgen >/dev/null 2>&1; then
    echo "wasm-bindgen CLI not found. Install it with:" >&2
    echo "  cargo install wasm-bindgen-cli --version 0.2.130" >&2
    exit 1
fi

cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir www/pkg \
    target/wasm32-unknown-unknown/release/tetris_wasm.wasm

echo "Built www/pkg"
