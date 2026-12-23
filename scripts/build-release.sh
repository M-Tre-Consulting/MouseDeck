#!/usr/bin/env bash
# =============================================================================
# MouseDeck - Local build of the release packages (replaces the CI)
# =============================================================================
# Creates .deb, .rpm, AppImage, .pkg.tar.zst and SHA256SUMS.txt in
# dist/release/v<version>/. Only needs podman (or docker).
#
# Usage:
#   bash scripts/build-release.sh 1.1.0             # from the working copy
#   bash scripts/build-release.sh 1.1.0 --publish   # also creates the GitHub release
#
# With --publish the working copy must be clean and already pushed to origin,
# so that the tag matches the sources of the packages exactly.
# =============================================================================
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

die() { echo "Error: $*" >&2; exit 1; }
log() { echo "==> $*"; }

VERSION="${1:-}"; VERSION="${VERSION#v}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give a version, e.g.: $0 1.1.0"
TAG="v$VERSION"
PUBLISH=false
NOTES="docs/releases/$TAG.md"
case "${2:-}" in
    "") ;;
    --publish) PUBLISH=true ;;
    *) die "unknown option: $2" ;;
esac

ENGINE="$(command -v podman || command -v docker)" || die "podman or docker is required"

if $PUBLISH; then
    command -v gh >/dev/null || die "GitHub CLI (gh) is required"
    [ -f "$NOTES" ] || die "missing release notes: $NOTES"
    [ -z "$(git status --porcelain)" ] || die "there are uncommitted changes"
    git fetch --quiet --tags origin
    git merge-base --is-ancestor HEAD origin/main || die "HEAD is not on origin/main: run git push first"
    ! gh release view "$TAG" >/dev/null 2>&1 || die "release $TAG already exists"
    COMMIT="$(git rev-parse HEAD)"
    if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
        [ "$(git rev-parse "$TAG^{commit}")" = "$COMMIT" ] || die "tag $TAG points to another commit"
    fi
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/src" "$WORK/out"

# tar -m: fresh dates, otherwise the Cargo cache may ignore changed files
log "Copying the sources and setting version $VERSION"
git ls-files -z --cached --others --exclude-standard \
    | while IFS= read -r -d '' f; do if [ -e "$f" ]; then printf '%s\0' "$f"; fi; done \
    | tar --null -T - -cf - | tar -xmf - -C "$WORK/src"
bash "$WORK/src/scripts/set-version.sh" "$VERSION"

JOBS=$(( ($(nproc) + 1) / 2 ))

LOGS="$ROOT_DIR/dist/release/logs"
mkdir -p "$LOGS"
log "Building (log in dist/release/logs/build.log)"
{
    "$ENGINE" build -t mousedeck-build scripts/release
    "$ENGINE" run --rm --security-opt label=disable \
        -e CARGO_BUILD_JOBS="$JOBS" -e VERSION="$VERSION" \
        -v "$WORK/src:/src:ro" -v "$WORK/out:/out" -v mousedeck-cache:/cache \
        mousedeck-build bash /src/scripts/release/package.sh
} >"$LOGS/build.log" 2>&1 || { tail -n 40 "$LOGS/build.log" >&2; die "build failed"; }

for ext in deb rpm AppImage pkg.tar.zst; do
    compgen -G "$WORK/out/*.$ext" >/dev/null || die "missing .$ext package"
done
(cd "$WORK/out" && sha256sum -- * > SHA256SUMS.txt)

OUT="$ROOT_DIR/dist/release/$TAG"
rm -rf "$OUT"
cp -r "$WORK/out" "$OUT"
log "Packages ready in dist/release/$TAG:"
ls -lh "$OUT"

if $PUBLISH; then
    log "Publishing $TAG on GitHub"
    gh release create "$TAG" "$OUT"/* --target "$COMMIT" --title "$TAG" --notes-file "$NOTES"
fi
