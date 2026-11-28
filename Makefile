.DEFAULT_GOAL := help

BIN := target/debug/orbis
DEV_APP := target/debug/Orbis.app
RELEASE_BIN := target/release/orbis
APP_BUNDLE := target/release/bundle/Orbis Music.app

.PHONY: help build run release mac bundle sign open install test check clean clean-all

help: ## Show available targets
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "  make %-10s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

build: ## Build debug binary and dev-sign
	cargo build -p orbis-cli
	./scripts/dev-sign.sh "$(BIN)" "$(DEV_APP)"

run: build ## Build, dev-sign, and launch debug app
	"./$(DEV_APP)/Contents/MacOS/orbis"

release: ## Build optimized release binary
	cargo build --release -p orbis-cli

mac: ## Build release binary and package Orbis Music.app
	./scripts/bundle-macos.sh --build

bundle: ## Package Orbis Music.app from existing release binary
	./scripts/bundle-macos.sh

sign: mac ## Package Orbis-Music-macos.zip and minisign it for the in-app updater
	./scripts/sign-release.sh

open: ## Launch built Orbis Music.app
	open "$(APP_BUNDLE)"

install: ## Install Orbis Music.app into /Applications
	rm -rf "/Applications/Orbis Music.app"
	cp -R "$(APP_BUNDLE)" /Applications/

test: ## Run all workspace tests
	cargo test --workspace

check: ## Type-check entire workspace
	cargo check --workspace

clean: ## Remove stale old build caches while keeping active caches for fast rebuilds
	@python3 scripts/clean-stale.py

clean-all: ## Remove entire target directory (full cold rebuild)
	cargo clean
