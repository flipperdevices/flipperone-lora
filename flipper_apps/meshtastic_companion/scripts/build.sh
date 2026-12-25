#!/bin/sh
# Build the Meshtastic app on the Flipper One itself and install it into ~/Apps.
#
#   ./scripts/build.sh              # target/appimage/meshtastic-aarch64.fap.AppImage
#   ./scripts/build.sh --install    # ... and put it in ~/Apps/Radio Module
#
# Needs cargo, python3 and curl on the device. Everything else is fetched by pinned
# version and checked: the AppImage tools by the framework's tools.lock, the Unifont
# glyphs by common/radio_panel/scripts/pack_unifont.py.
set -eu

HERE=$(cd "$(dirname "$0")/.." && pwd)
FW=$HERE/vendor/flipctl-slint
PANEL=$HERE/../common/radio_panel
APP=meshtastic
OUT=$HERE/target/appimage
TOOLS=$OUT/tools
DEST="$HOME/Apps/Radio Module"

step() { echo "== $(date +%H:%M:%S) $*"; }
die() { echo "build.sh: $*" >&2; exit 1; }

[ "$(uname -m)" = aarch64 ] || die "builds on the Flipper One (aarch64)"
[ -f "$FW/tools/appimage/tools.lock" ] || die "vendor/flipctl-slint is missing: git submodule update --init"

step "AppImage tools by tools.lock"
mkdir -p "$TOOLS"
tr -d '\015' < "$FW/tools/appimage/tools.lock" > "$TOOLS/tools.lock"
while read -r name url sum; do
    case "$name" in appimagetool-aarch64|runtime-aarch64) ;; *) continue ;; esac
    if ! echo "$sum  $TOOLS/$name" | sha256sum -c --quiet >/dev/null 2>&1; then
        curl -fsSL -o "$TOOLS/$name.part" "$url"
        mv -f "$TOOLS/$name.part" "$TOOLS/$name"
        echo "$sum  $TOOLS/$name" | sha256sum -c --quiet || die "$name does not match tools.lock"
    fi
    chmod 755 "$TOOLS/$name"
done < "$TOOLS/tools.lock"

step "Unifont glyphs"
[ -f "$PANEL/assets/unifont.bin" ] || python3 "$PANEL/scripts/pack_unifont.py"

step "app (cargo build --release --locked)"
# one target directory for the mesh apps: they share most of their dependencies
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HERE/../target/native}"
cargo test --release --locked --lib --manifest-path "$HERE/Cargo.toml"
cargo build --release --locked --manifest-path "$HERE/Cargo.toml"
BIN=$CARGO_TARGET_DIR/release/meshtastic-app

step "bundle"
version=$(git -C "$HERE" describe --always --dirty 2>/dev/null || date +%Y%m%d)
appdir=$OUT/$APP/AppDir
bundle=$OUT/$APP-aarch64.fap.AppImage
rm -rf "$appdir"
mkdir -p "$OUT/tmp"
python3 "$FW/tools/appimage/bundle.py" stage "$HERE" "$appdir" --binary "$BIN" --version "$version" --repo "$FW"
cp "$PANEL/assets/UNIFONT-LICENSE.txt" "$appdir/"
rm -f "$bundle"
SOURCE_DATE_EPOCH=$(date +%s) ARCH=aarch64 TMPDIR=$OUT/tmp "$TOOLS/appimagetool-aarch64" --appimage-extract-and-run -n \
    --comp zstd --mksquashfs-opt -Xcompression-level --mksquashfs-opt 19 \
    --runtime-file "$TOOLS/runtime-aarch64" "$appdir" "$bundle"
ls -la "$bundle"

if [ "${1:-}" = --install ]; then
    step "install into $DEST"
    mkdir -p "$DEST"
    # a running copy keeps its file: the new one takes the name beside it
    cp "$bundle" "$DEST/.$APP.new"
    mv -f "$DEST/.$APP.new" "$DEST/$APP-aarch64.fap.AppImage"
    echo "installed; close Meshtastic (Close) if it is running and open it again"
fi
step "done"
