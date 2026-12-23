#!/usr/bin/env bash
# Builds (if needed) and starts MouseDeck from source.
set -e
export PATH="$HOME/.cargo/bin:$PATH"
exec cargo run --release --manifest-path "$(dirname "${BASH_SOURCE[0]}")/Cargo.toml" -- "$@"
