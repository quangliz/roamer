# Roamer — one native Rust/X11 runtime.

INSTALL_DIR ?= $(HOME)/.roamer
BIN = target/release/roamer
RUST_SRCS = $(shell find src -type f -name '*.rs' 2>/dev/null)

.PHONY: all release headless clean install uninstall test smoke live-openai-smoke install-deps

all: release

release: Cargo.toml Cargo.lock $(RUST_SRCS)
	cargo build --locked --release

headless: Cargo.toml Cargo.lock $(RUST_SRCS)
	cargo build --locked --release

clean:
	cargo clean

test:
	cargo test --locked --all-targets
	cargo build --locked --release
	bash -n install.sh scripts/smoke.sh scripts/live-openai-smoke.sh tests/fixtures/fake_mcp.sh
	ROAMER_BIN="$(CURDIR)/$(BIN)" ./scripts/smoke.sh

smoke: headless
	ROAMER_BIN="$(CURDIR)/$(BIN)" ./scripts/smoke.sh

live-openai-smoke: headless
	ROAMER_BIN="$(CURDIR)/$(BIN)" ./scripts/live-openai-smoke.sh

install:
	./install.sh

uninstall:
	rm -rf "$(INSTALL_DIR)"
	rm -f "$(HOME)/.local/bin/roamer" "$(HOME)/.local/bin/roamer-ask" \
		"$(HOME)/.local/bin/roamer-agent" "$(HOME)/.local/bin/roamerctl"

# Kept as a friendly compatibility target: there are no Python/runtime packages.
install-deps:
	@echo "Roamer has no Python or GTK dependencies. Install X11/Cairo/Pango development packages, then run make install."
