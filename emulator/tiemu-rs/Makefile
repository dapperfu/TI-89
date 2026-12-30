CARGO ?= cargo

.PHONY: build run test clean lint format help

help:
	@echo "build   compile the workspace"
	@echo "run     launch tiemu-rs"
	@echo "test    run workspace tests"
	@echo "clean   remove build output"
	@echo "lint    run clippy"
	@echo "format  run rustfmt"

build:
	$(CARGO) build --workspace

run: build
	$(CARGO) run -p tiemu --

test:
	$(CARGO) test --workspace

clean:
	$(CARGO) clean

lint:
	$(CARGO) clippy --workspace --all-targets -- -D warnings

format:
	$(CARGO) fmt --all
