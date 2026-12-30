# tiemu-rs

Rust replacement for TiEmu. It emulates the TI-89, TI-89 Titanium, TI-92, TI-92+, and Voyage 200. The 68000 and the TI ASIC are Rust. The window is egui on eframe.

The program is licensed under the GNU GPL version 2, or (at your option) any later version. See `LICENSE`.

AMS images are not included. Point the program at a ROM dump you own. Raw dumps and TiEmu `img v2` files load directly.

```
make -C tiemu-rs test
make -C tiemu-rs run
```

`TIEMU_RS_ROM_DIR` may contain `ti89.rom`, `ti89t.rom`, `ti92.rom`, `ti92p.rom`, and `v200.rom` for the ignored boot checks.

## TI-89 Titanium for the web

`crates/titanium` is a calculator that runs in the browser and on the desktop, with TiEmu's "TI-89 Titanium" skin. It starts with PedroM, the free OS that TiEmu ships. To run TI's AMS, drop your own `.89u` file (or a ROM dump) on the window.

Build the web version into `dist/`, then serve that folder with any web server:

```
tools/build-web.sh
python3 -m http.server 8089 --bind 127.0.0.1 --directory dist
```

The build needs the `wasm32-unknown-unknown` target and the `wasm-bindgen` CLI at the version in `Cargo.lock`; the script says how to install it. Opening `dist/index.html` as a file does not work, because browsers load WebAssembly only from a server.

Run the same program on the desktop:

```
cargo run --release -p titanium
```

What it adds to TiEmu:

- RAM, archive and OS are saved automatically and return on the next visit. The browser keeps them in IndexedDB, the desktop in `~/.local/share/titanium`. Clearing the site's data erases them, so export anything important.
- Four memory slots, export and import of the whole calculator, and rewind by up to a minute.
- A big screen, at least twice the built-in size where the window allows, in its own resizable window. On the desktop it is a separate window. Double-click the calculator's screen to open it.
- Three looks for the screen: smooth edges, LCD dots with gaps and a faint shadow, or plain squares. Each is drawn at the exact output size.
- PNG screenshots of the screen (up to 2560×1600) or the whole calculator, with the same look as the display or another. GIF recording.
- Typing on the PC keyboard, including capitals and symbols, and pasting text. TiEmu's own key map is an option.
- Files dropped on the window go to the calculator over the emulated link.
- Speed from ¼× to as fast as possible, screen colours, a screen-only view, and a small debugger.

## Programs in one file, and links to them

A `.titanium` file is either a saved calculator or a pack of programs. A saved calculator contains its OS, so do not publish one made with AMS. A pack contains only programs:

```
cargo run --release -p titanium --example pack -- programs.titanium *.89p *.89f
```

Add `?load=` and an address to the calculator's page to open any file it understands, for example `index.html?load=programs.titanium`. Files from another site need that site to allow it (CORS), and the calculator asks before taking them. Programs wait until AMS is running, because PedroM cannot run TI-BASIC. On the desktop, name the files on the command line.

A page that contains the calculator can call `openFile(name, bytes)`, `sendProgram(name, bytes)` and `status()`, which `titanium.js` exports.

## Accuracy

`tools/oracle.sh` compares the Rust 68000 with TiEmu's UAE core on random machine states for every opcode. Instruction timing follows the 68000 manual, because TiEmu's build charges nothing for taken branches. Not emulated: the USB port and sound over the link port.

The AMS tests need an OS file you own:

```
TITANIUM_OS=/path/to/os.89u cargo test --release -p titanium
```

## Links

- TI-89 programs to run on it: https://github.com/dapperfu/TI-89
- TiEmu home page: http://lpg.ticalc.org/prj_tiemu/
- TiEmu source: https://github.com/debrouxl/tiemu

## Credits

TiEmu is by Romain Liévin, Julien Blache, Kevin Kofler and others. The Titanium skin is by Iñaki Navarro. PedroM is by Patrick Pélissier. TI-89 Titanium and AMS belong to Texas Instruments.
