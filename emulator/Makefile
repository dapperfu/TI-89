# Build and run the TI-89 Titanium calculator. `make help` lists the targets.
CARGO ?= cargo
RUST := tiemu-rs
DOCS := ../docs
PACK := $(DOCS)/programs.titanium
TITANIUM := $(CARGO) run --release --locked -p titanium

# Your own copy of TI's operating system. PedroM, the free OS that TiEmu ships and the calculator
# starts with, cannot run TI-BASIC.
OS ?= $(wildcard ../TI89Titanium_OS.89u)
# A saved calculator already has its OS and programs, so they are only sent to a new one, or when
# OS= is on the command line.
SAVED := $(wildcard $(or $(XDG_DATA_HOME),$(HOME)/.local/share)/titanium/flash)
FILES := $(if $(and $(SAVED),$(filter-out command,$(firstword $(origin OS)))),,$(OS) $(PACK))

.PHONY: help build run web bundle test clean

help:
	@echo "build   compile the calculator for the desktop"
	@echo "run     run it, with TI's OS (OS=file.89u) and every program loaded the first time"
	@echo "web     build the WebAssembly calculator and put it in docs/ for GitHub Pages"
	@echo "bundle  pack every program in this repository into docs/programs.titanium"
	@echo "test    run the emulator's tests"
	@echo "clean   remove build output"

build:
	cd $(RUST) && $(CARGO) build --release --locked -p titanium

run: build
	cd $(RUST) && $(TITANIUM) --bin titanium -- $(foreach f,$(FILES),"$(abspath $(f))")

# GitHub Pages serves docs/, so the site changes once this is committed and pushed.
web: bundle
	rm -rf $(RUST)/dist
	$(RUST)/tools/build-web.sh
	rm -rf $(DOCS)/emu/snippets
	cp -r $(addprefix $(RUST)/dist/,titanium.js titanium_bg.wasm snippets LICENSE.txt PEDROM.txt) $(DOCS)/emu/

bundle:
	cd .. && find "$$PWD" -path "$$PWD/emulator" -prune -o -name '*.89[pfe]' -print0 | LC_ALL=C sort -z | \
	  (cd emulator/$(RUST) && xargs -0 -x $(TITANIUM) --example pack -- "$(abspath $(PACK))")

test:
	cd $(RUST) && $(CARGO) test --release --locked

clean:
	cd $(RUST) && $(CARGO) clean
	rm -rf $(RUST)/dist
