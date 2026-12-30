#!/bin/sh
# Copy everything needed to build the emulator into a folder, laid out like the TiEmu tree.
# Usage: tools/export-source.sh DESTINATION
# An existing destination is refreshed only if this script made it.
set -eu
[ $# -eq 1 ] || { sed -n '2,4p' "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/../.." && pwd)
dest=$1
if [ -e "$dest" ] && [ ! -e "$dest/.exported" ]; then
  echo "$dest exists and was not made by this script" >&2
  exit 1
fi
mkdir -p "$dest"
cd "$root"
# Build output stays out, and so does anything that holds TI's operating system.
rsync -a --delete --delete-excluded \
  --exclude=/tiemu-rs/target --exclude=/tiemu-rs/dist --exclude=/.exported --exclude=/README.md \
  --exclude='*.89u' --exclude='*.rom' --exclude='*.sav' --exclude='*.titanium' --exclude='*.trstate' \
  --relative \
  tiemu-rs pedrom/pedrom.txt pedrom/pedrom89ti.tib pedrom/pedrom-src.tar.bz2 \
  skins/README skins/ti89.map skins/ti89.skn skins/ti89t.skn misc/romcalls.lst \
  plans/20261216_185306_tiemu-rs.md \
  src/core src/gui/calc/skinkeys.c src/gui/calc/skinops.c src/ipc/ctrl/extctrl.c COPYING LICENSES "$dest/"
cat > "$dest/README.md" <<'R'
# TI-89 Titanium emulator

Source of the web calculator: a Rust port of [TiEmu](http://lpg.ticalc.org/prj_tiemu/) ([source](https://github.com/debrouxl/tiemu)) with an egui window.

**Licence: GNU GPL version 2 or later** (see `COPYING`). This differs from the rest of this repository, which is BSD 3-Clause.

- `tiemu-rs/` is the emulator. Its [README](tiemu-rs/README.md) explains how to build it for the web and the desktop.
- `pedrom/` holds PedroM, the free OS built into the calculator, with its source.
- `plans/` holds the design document that comments in the code refer to.
- `skins/`, `misc/` and `src/` come from TiEmu 3.03. `src/` holds the C files that the port follows and that the design document cites. They are not part of the program; `tools/oracle.sh` builds the processor in `src/core/uae/` to test the Rust one against it.

TI's own operating system is not included.
R
touch "$dest/.exported"
