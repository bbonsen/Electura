#!/bin/sh
# Build the core as WebAssembly and put it where the UI loads it from.
# Needs the wasm target once: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")/.."
cargo build -p electura-wasm --target wasm32-unknown-unknown --release
mkdir -p ui/core
cp target/wasm32-unknown-unknown/release/electura_wasm.wasm ui/core/electura.wasm
echo "ui/core/electura.wasm: $(wc -c < ui/core/electura.wasm | tr -d ' ') bytes"
