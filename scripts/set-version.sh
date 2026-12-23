#!/usr/bin/env bash
# Sets the version in Cargo.toml, Cargo.lock and PKGBUILD.
# Usage: bash scripts/set-version.sh 1.1.0
set -euo pipefail

VERSION="${1:-}"; VERSION="${VERSION#v}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Error: give a version, e.g.: $0 1.1.0" >&2; exit 1; }
cd "$(dirname "${BASH_SOURCE[0]}")/.."

sed -i -E "0,/^version = /s/^version = .*/version = \"$VERSION\"/" Cargo.toml
sed -i -E "/^name = \"mousedeck\"$/{n;s/^version = .*/version = \"$VERSION\"/}" Cargo.lock
sed -i -E "s/^pkgver=.*/pkgver=$VERSION/" packaging/arch/PKGBUILD
