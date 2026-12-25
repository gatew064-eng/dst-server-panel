#!/bin/sh
# Rebuild the Rust WebAssembly client, then embed it in the native service.
set -eu
cd "$(dirname "$0")"
case "$(uname -s)-$(uname -m)" in Linux-x86_64) ;; *) echo "Requires Linux x86_64" >&2; exit 1;; esac
export CARGO_TARGET_DIR="$PWD/target"
if [ "${REBUILD_WEB:-1}" = 1 ]; then
    cargo build --release --locked -p camp-web --target wasm32-unknown-unknown
    wasm-bindgen target/wasm32-unknown-unknown/release/camp_web.wasm --target web --no-typescript --out-dir dist --out-name panel
fi
test -s dist/panel.js && test -s dist/panel_bg.wasm
cargo build --release --locked -p camp-service --bin dst-console
mkdir -p ../bin
install -m 755 target/release/dst-console ../bin/.dst-console.new
mv -f ../bin/.dst-console.new ../bin/dst-console
../bin/dst-console --help

