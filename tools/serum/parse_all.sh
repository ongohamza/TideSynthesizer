#!/usr/bin/env bash
# P1 corpus smoke: parse every local Serum 2 factory preset with src/serum.
# Usage: bash tools/serum/parse_all.sh   (TIDE_SERUM_ROOT overridable)
set -euo pipefail
cd "$(dirname "$0")/../.."
export RUSTUP_HOME=$PWD/work/toolchain
export CARGO_HOME=$PWD/work/cargo
export RUSTUP_TOOLCHAIN=stable
export CARGO_TARGET_DIR=$PWD/work/target
export TIDE_SERUM_ROOT="${TIDE_SERUM_ROOT:-$HOME/Documents/Xfer/Serum 2 Presets}"
cargo test --locked --release --features standalone --lib -- --ignored parse_entire_local_corpus
