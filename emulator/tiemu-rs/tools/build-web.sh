#!/bin/sh
# Build the web calculator into dist/. Any static web server can serve that folder.
# Needs the wasm32-unknown-unknown target and the wasm-bindgen CLI at the version in Cargo.lock.
set -eu
cd "$(dirname "$0")/.."
want=$(sed -n '/^name = "wasm-bindgen"$/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)
have=$(wasm-bindgen --version | cut -d' ' -f2)
if [ "$want" != "$have" ]; then
  echo "wasm-bindgen CLI is $have but Cargo.lock has $want. Run:" >&2
  echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi
cargo build --release --locked -p titanium --lib --target wasm32-unknown-unknown
mkdir -p dist
wasm-bindgen --target web --no-typescript --out-dir dist \
  target/wasm32-unknown-unknown/release/titanium.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -O3 -o dist/titanium_bg.wasm dist/titanium_bg.wasm
fi
cp crates/titanium/web/index.html dist/
# The GPL asks for the licence to travel with the program.
cp LICENSE dist/LICENSE.txt
cp ../pedrom/pedrom.txt dist/PEDROM.txt
ls -l dist
