# ==============================================================================
# OP WORKSTATION PERFORMANCE & LLM SUITE — MAKEFILE
# ==============================================================================

.PHONY: all build build-release check test test-verbose install install-user install-system uninstall clean help

CARGO ?= cargo
CRATES_DIR := crates

all: build-release

build:
	$(CARGO) build

build-release:
	$(CARGO) build --release

check:
	$(CARGO) check

test:
	$(CARGO) test -- --test-threads=1

test-verbose:
	$(CARGO) test -- --nocapture --test-threads=1

install:
	./install.sh

install-user:
	./install.sh --user

install-system:
	./install.sh --system

uninstall:
	./install.sh --uninstall

clean:
	$(CARGO) clean

help:
	@echo "Available targets:"
	@echo "  make build          Build debug binaries"
	@echo "  make build-release  Build optimized release binaries (op, op-gui)"
	@echo "  make check          Run fast type/borrow checking"
	@echo "  make test           Run all 7 multi-vector edge case test suites"
	@echo "  make test-verbose   Run tests with full hardware console telemetry"
	@echo "  make install        Auto-detect and install binaries and desktop files"
	@echo "  make install-user   Install to ~/.local/bin (no root required)"
	@echo "  make install-system Install to /usr/local/bin and systemd (requires sudo)"
	@echo "  make uninstall      Remove all installed binaries and services"
	@echo "  make clean          Clean Cargo target build directory"
