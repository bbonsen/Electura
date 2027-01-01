#!/bin/sh
# Build the core as WebAssembly and put it where the UI loads it from, with the list of features
# (the folders in ui/src/features) the UI is to load, the help pages (docs/help) and the example plugins.
# Needs the wasm target once: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")/.."
cargo build -p electura-wasm --target wasm32-unknown-unknown --release
mkdir -p ui/core
cp target/wasm32-unknown-unknown/release/electura_wasm.wasm ui/core/electura.wasm
echo "ui/core/electura.wasm: $(wc -c < ui/core/electura.wasm | tr -d ' ') bytes"
cargo build -p electura-plugin --examples --target wasm32-unknown-unknown --release
mkdir -p ui/core/plugins
for plugin in parts_check parts_list ring; do
  cp "target/wasm32-unknown-unknown/release/examples/$plugin.wasm" "ui/core/plugins/$(echo $plugin | tr _ -).wasm"
done
node scripts/features.mjs
node scripts/help.mjs
