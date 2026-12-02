set shell := ["bash", "-euo", "pipefail", "-c"]

bin := "target/debug/orbis"
dev_app := "target/debug/Orbis.app"
release_bin := "target/release/orbis"
app_bundle := "target/release/bundle/Orbis Music.app"

alias dev := run

# List the available recipes
default:
    @just --list

# Build the debug binary and dev-sign it
build:
    cargo build -p orbis-cli
    ./scripts/dev-sign.sh "{{bin}}" "{{dev_app}}"

# Build, dev-sign and launch the debug app
run: build
    "./{{dev_app}}/Contents/MacOS/orbis"

# Type-check all workspace crates
check:
    cargo check --workspace --all-targets

# Run all workspace tests
test:
    cargo test --workspace --locked

# Run the formatting check and strict clippy lints
lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Format all code
fmt:
    cargo fmt --all

# Check licenses and security advisories (requires cargo-deny)
deny:
    cargo deny --all-features --config .github/deny.toml check

# Check documentation links and warnings
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Build the optimized release binary
release:
    cargo build --release -p orbis-cli

# Build release binary with line-table debug symbols for flamegraphs/samply
profile:
    cargo build --profile profiling -p orbis-cli

# Build the smallest distribution binary (what CI ships)
dist:
    cargo build --profile dist -p orbis-cli

# Build the release binary and package Orbis Music.app
mac:
    ./scripts/bundle-macos.sh --build

# Build and package Orbis Music.app for Intel Mac (x86_64)
mac-intel:
    PATH="$HOME/.cargo/bin:$PATH" MACOSX_DEPLOYMENT_TARGET=11.0 ORBIS_TARGET=x86_64-apple-darwin ./scripts/bundle-macos.sh --build

# Package Orbis Music.app from the existing release binary
bundle:
    ./scripts/bundle-macos.sh

# Package Orbis-Music-macos.zip and minisign it for the in-app updater
sign: mac
    ./scripts/sign-release.sh

# Launch the built Orbis Music.app
open:
    open "{{app_bundle}}"

# Install Orbis Music.app into /Applications
install:
    rm -rf "/Applications/Orbis Music.app"
    cp -R "{{app_bundle}}" /Applications/

# Remove stale old build caches while keeping the active ones for fast rebuilds
clean:
    python3 scripts/clean-stale.py

# Remove the whole target directory (full cold rebuild)
clean-all:
    cargo clean
