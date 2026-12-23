#!/usr/bin/env bash
# Run by build-release.sh inside the container: compiles and creates the packages.
# Inputs: /src (sources, read-only), /cache, $VERSION. Output: /out.
set -euo pipefail

export CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/cache/target
cd /src
cargo build --release --locked

mkdir /stage
cp "$CARGO_TARGET_DIR/release/mousedeck" /stage/mousedeck
[ "$(/stage/mousedeck --version)" = "MouseDeck $VERSION" ]

for format in deb rpm archlinux; do
    nfpm package --config packaging/nfpm.yaml --packager "$format" --target /out/
done

APPDIR=/stage/AppDir
install -Dm755 /stage/mousedeck "$APPDIR/usr/bin/mousedeck"
install -m644 packaging/mousedeck.desktop "$APPDIR/mousedeck.desktop"
install -m644 packaging/icons/mousedeck_256.png "$APPDIR/mousedeck.png"
ln -s mousedeck.png "$APPDIR/.DirIcon"
ln -s usr/bin/mousedeck "$APPDIR/AppRun"
mksquashfs "$APPDIR" /stage/app.squashfs -root-owned -noappend -comp zstd -quiet -no-progress
cat /opt/appimage-runtime /stage/app.squashfs > "/out/MouseDeck-$VERSION-x86_64.AppImage"
chmod 755 /out/*.AppImage
