#!/bin/sh
# Retake every screenshot, then rebuild index.html. Needs Rust, Python with Pillow, and TI's OS file.
#   docs/tools/shots.sh [OS.89u] [path to tiemu-rs]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
os=$(realpath "${1:-$root/TI89Titanium_OS.89u}")
rust=$(realpath "${2:-$root/emulator/tiemu-rs}")
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
export PYTHONDONTWRITEBYTECODE=1
python3 "$here/content.py" > "$tmp/script"
find "$root" -path "$root/emulator" -prune -o -name '*.89[pfe]' -print | sort > "$tmp/files"
(cd "$rust" && xargs -d '\n' cargo run --release --locked -p titanium --example capture -- "$os" "$tmp/script" "$tmp/out" < "$tmp/files")
python3 "$here/shrink.py" "$tmp/out" "$root/docs/screens"
python3 "$here/build_index.py"
