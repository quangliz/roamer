# Roamer — lightweight desktop pet
# Dependencies: cargo rustc libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev libpango1.0-dev librsvg2-dev

AGENT_PYTHON ?= $(shell if [ -x venv/bin/python ]; then echo venv/bin/python; elif [ -x "$(HOME)/.roamer/venv/bin/python" ]; then echo "$(HOME)/.roamer/venv/bin/python"; else echo python3; fi)

PREFIX   ?= /usr/local
BIN       = roamer
RUST_SRCS = $(shell find src -type f -name '*.rs' 2>/dev/null)

.PHONY: all clean install uninstall install-deps test smoke compile-mascots

all: $(BIN)

$(BIN): Cargo.toml Cargo.lock $(RUST_SRCS)
	cargo build --release
	tmp="$(BIN).tmp.$$$$"; \
	trap 'rm -f "$$tmp"' EXIT INT TERM; \
	install -m755 target/release/$(BIN) "$$tmp"; \
	mv -f "$$tmp" $(BIN); \
	trap - EXIT INT TERM

clean:
	cargo clean
	rm -f $(BIN)
	find agent scripts -type d -name __pycache__ -prune -exec rm -rf {} +

test: all
	cargo test
	PYTHONDONTWRITEBYTECODE=1 python3 -m py_compile agent/*.py scripts/*.py
	find agent scripts -type d -name __pycache__ -prune -exec rm -rf {} +
	bash -n roamer-ask scripts/smoke.sh
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/roamerctl.py --help >/dev/null
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_roamer_socket_client.py
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_roamer_ask.py
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_harness_policy.py
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_mcp_client.py
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_trace_eval.py
	PYTHONDONTWRITEBYTECODE=1 $(AGENT_PYTHON) scripts/check_context_state.py
	PYTHONDONTWRITEBYTECODE=1 $(AGENT_PYTHON) scripts/check_memory_lifecycle.py
	./scripts/smoke.sh

smoke: all
	./scripts/smoke.sh

compile-mascots:
	python3 scripts/compile_animated_svg.py \
		assets/pets/clawd-crab-walking.svg \
		assets/pets/clawd-idle-living.svg \
		assets/pets/clawd-happy.svg \
		assets/pets/clawd-sleeping.svg \
		assets/pets/clawd-working-thinking.svg

INSTALL_DIR ?= $(HOME)/.roamer

install: $(BIN)
	mkdir -p $(INSTALL_DIR)/bin
	install -m755 $(BIN) $(INSTALL_DIR)/bin/$(BIN)
	install -m755 roamer-ask $(INSTALL_DIR)/bin/roamer-ask
	cp -r agent $(INSTALL_DIR)/
	mkdir -p $(INSTALL_DIR)/assets
	cp -r assets/pets $(INSTALL_DIR)/assets/
	mkdir -p $(HOME)/.local/bin
	ln -sf $(INSTALL_DIR)/bin/$(BIN) $(HOME)/.local/bin/$(BIN)
	ln -sf $(INSTALL_DIR)/bin/roamer-ask $(HOME)/.local/bin/roamer-ask

uninstall:
	rm -rf $(INSTALL_DIR)
	rm -f $(HOME)/.local/bin/$(BIN)
	rm -f $(HOME)/.local/bin/roamer-ask

install-deps:
	mkdir -p $(INSTALL_DIR)
	python3 -m venv $(INSTALL_DIR)/venv
	$(INSTALL_DIR)/venv/bin/pip install --upgrade pip
	$(INSTALL_DIR)/venv/bin/pip install -r agent/requirements.txt
