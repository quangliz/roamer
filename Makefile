# Roamer — lightweight desktop pet
# Dependencies: libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev libpango1.0-dev

CC       ?= gcc
CFLAGS   ?= -O2 -Wall -Wextra
PKG       = x11 xext xfixes xrender cairo pangocairo
PKG_LIBS  = $(shell pkg-config --libs $(PKG)) -lm
PKG_CF    = $(shell pkg-config --cflags $(PKG))
CFLAGS   += $(PKG_CF)

PREFIX   ?= /usr/local
BIN       = roamer
SRCDIR    = src
OBJDIR    = build

SRCS      = $(wildcard $(SRCDIR)/*.c)
OBJS      = $(patsubst $(SRCDIR)/%.c,$(OBJDIR)/%.o,$(SRCS))

.PHONY: all clean install uninstall install-deps test smoke

all: $(BIN)

$(BIN): $(OBJS)
	$(CC) $(CFLAGS) -o $@ $^ $(PKG_LIBS)

$(OBJDIR)/%.o: $(SRCDIR)/%.c | $(OBJDIR)
	$(CC) $(CFLAGS) -c -o $@ $<

$(OBJDIR):
	mkdir -p $(OBJDIR)

clean:
	rm -rf $(OBJDIR) $(BIN)
	find agent scripts -type d -name __pycache__ -prune -exec rm -rf {} +

test: all
	PYTHONDONTWRITEBYTECODE=1 python3 -m py_compile agent/*.py scripts/*.py
	find agent scripts -type d -name __pycache__ -prune -exec rm -rf {} +
	bash -n roamer-ask scripts/smoke.sh
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/roamerctl.py --help >/dev/null
	PYTHONDONTWRITEBYTECODE=1 python3 scripts/check_harness_policy.py
	./scripts/smoke.sh

smoke: all
	./scripts/smoke.sh

INSTALL_DIR ?= $(HOME)/.roamer

install: $(BIN)
	mkdir -p $(INSTALL_DIR)/bin
	install -m755 $(BIN) $(INSTALL_DIR)/bin/$(BIN)
	install -m755 roamer-ask $(INSTALL_DIR)/bin/roamer-ask
	cp -r agent $(INSTALL_DIR)/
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
