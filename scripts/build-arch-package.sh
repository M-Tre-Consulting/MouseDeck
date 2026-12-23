#!/usr/bin/env bash
# Builds the Arch Linux package in dist/, directly on this system.
# Usage: bash scripts/build-arch-package.sh [--install]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
command -v makepkg >/dev/null || { echo "Error: makepkg is required (Arch Linux or derivatives)" >&2; exit 1; }

OPTIONS=()
case "${1:-}" in
    "") ;;
    -i|--install) OPTIONS=(--install) ;;
    *) echo "Error: unknown option: $1" >&2; exit 1 ;;
esac

BUILD="$(mktemp -d)"
trap 'rm -rf "$BUILD"' EXIT
mkdir -p "$ROOT_DIR/dist"
cd "$ROOT_DIR/packaging/arch"
BUILDDIR="$BUILD" SRCDEST="$BUILD" PKGDEST="$ROOT_DIR/dist" makepkg --force --nodeps "${OPTIONS[@]}"
