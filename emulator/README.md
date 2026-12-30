# TI-89 Titanium emulator

Source of the web calculator: a Rust port of [TiEmu](http://lpg.ticalc.org/prj_tiemu/) ([source](https://github.com/debrouxl/tiemu)) with an egui window.

**Licence: GNU GPL version 2 or later** (see `COPYING`). This differs from the rest of this repository, which is BSD 3-Clause.

- `tiemu-rs/` is the emulator. Its [README](tiemu-rs/README.md) explains how to build it for the web and the desktop.
- `pedrom/` holds PedroM, the free OS built into the calculator, with its source.
- `plans/` holds the design document that comments in the code refer to.
- `skins/`, `misc/` and `src/` come from TiEmu 3.03. `src/` holds the C files that the port follows and that the design document cites. They are not part of the program; `tools/oracle.sh` builds the processor in `src/core/uae/` to test the Rust one against it.

TI's own operating system is not included.
