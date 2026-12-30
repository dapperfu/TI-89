# TI-89 Titanium emulator

Source of the web calculator: a Rust port of [TiEmu](http://lpg.ticalc.org/prj_tiemu/) ([source](https://github.com/debrouxl/tiemu)) with an egui window.

**Licence: GNU GPL version 2 or later** (see `COPYING`). This differs from the rest of this repository, which is BSD 3-Clause.

- `tiemu-rs/` is the emulator. Its [README](tiemu-rs/README.md) explains how to build it for the web and the desktop.
- `pedrom/` holds PedroM, the free OS built into the calculator, with its source.
- `plans/` holds the design document that comments in the code refer to.
- `skins/`, `misc/` and `src/` come from TiEmu 3.03. `src/` holds the C files that the port follows and that the design document cites. They are not part of the program; `tools/oracle.sh` builds the processor in `src/core/uae/` to test the Rust one against it.

## Build and run

```
make build   # compile the desktop calculator
make run     # run it with every program loaded
make web     # build the WebAssembly calculator into ../docs for GitHub Pages
make bundle  # pack every program into ../docs/programs.titanium
```

The calculator starts with PedroM, which cannot run TI-BASIC. `make run` therefore installs `../TI89Titanium_OS.89u` the first time if you have put that file there; `make run OS=file.89u` uses another. `make web` also needs the `wasm32-unknown-unknown` target and the `wasm-bindgen` CLI.

TI's own operating system is not included.
