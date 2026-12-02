#!/usr/bin/env bash
# Build PTT Radio into the panel's AppImage.
#
# The pipeline is the framework's, in the framework's own containers: `ci/cross.Dockerfile`
# is what cross-builds flipctl, and `ci/bundle.Dockerfile` is what stages and packs its
# apps. Using them here is not only less code - it is what makes the bundle the same
# article flipctl builds for its own apps, and it answers the libc question by itself,
# since the cross image is Debian's and the device is Debian.
#
#   ./scripts/build.sh              # target/appimage/pttradio-aarch64.fap.AppImage
#   ./scripts/build.sh --install    # ... and put it in the device's ~/Apps
#
# What a host needs is docker and nothing else: no aarch64 toolchain, no zig.

set -euo pipefail

HERE=$(cd "$(dirname "$0")/.." && pwd)
FW=$HERE/vendor/flipctl-slint
APP=pttradio
TARGET=aarch64-unknown-linux-gnu
OUT=$HERE/target/appimage
TOOLS=$OUT/tools
# The apps' own target directory, the one the framework's build.sh uses too: another
# workspace and another feature set from flipctl's, sharing only the registry cache.
XT=$HERE/target/cross/apps
CARGO_HOME_DIR=$HERE/target/cross/home

DEVICE=${FLIPPER_HOST:-10.0.0.1}

die() { echo "build.sh: $*" >&2; exit 1; }

[ -d "$FW/tools/appimage" ] || die "no framework at $FW; run git submodule update --init"
[ -d "$HERE/vendor/codec2" ] || die "no codec2 sources at vendor/codec2; run git submodule update --init"
docker info >/dev/null 2>&1 || die "no docker daemon; start it (systemctl start docker)"

# The build images, built once each. Same files, same tags as the framework's own script,
# so a machine that has built flipctl already has them.
image() {
    local tag=$1 dockerfile=$2
    docker image inspect "$tag" >/dev/null 2>&1 && return
    echo "== building $tag ==" >&2
    docker build -q -t "$tag" -f "$dockerfile" "$FW/ci" >&2
}

# ---- the pinned tools ----------------------------------------------------------------
#
# appimagetool and the aarch64 runtime, by the hashes in the framework's own tools.lock.
# Only the three this bundle needs; the rest are Python and JavaScript runtimes.
fetch_tools() {
    mkdir -p "$TOOLS"
    local name url sum
    while read -r name url sum; do
        case "$name" in ''|'#'*) continue ;; esac
        case "$name" in appimagetool-x86_64|appimagetool-aarch64|runtime-aarch64) ;; *) continue ;; esac
        if ! echo "$sum  $TOOLS/$name" | sha256sum -c --quiet >/dev/null 2>&1; then
            echo "== fetching $name ==" >&2
            curl -fsSL -o "$TOOLS/$name.part" "$url"
            mv -f "$TOOLS/$name.part" "$TOOLS/$name"
            echo "$sum  $TOOLS/$name" | sha256sum -c --quiet
        fi
        chmod 755 "$TOOLS/$name"
    done < "$FW/tools/appimage/tools.lock"
}

# ---- Codec2, with the 450 bit/s mode the distro's build leaves out --------------------
#
# Built from the submodule in the same cross image that builds the app: one toolchain for
# both, so the two cannot disagree about libc. The sources are pinned by the submodule's
# own commit, so what lands in the bundle comes from the tree.
build_codec2() {
    # Built outside the submodule: its tree is somebody else's, and a build directory in
    # it would leave the submodule permanently dirty (`git status` inside it says `?? build/`),
    # which reads as a change to the framework rather than as output.
    local build=$HERE/target/codec2
    local lib=$build/src/libcodec2.so.1.1
    if [ -f "$lib" ]; then
        echo "== codec2: already built ==" >&2
        echo "$lib"
        return
    fi
    echo "== codec2: building in flipctl-cross ==" >&2
    docker run --rm -u "$(id -u):$(id -g)" -v "$HERE:/src" -w /src/vendor/codec2 \
        ptt-cross sh -c '
            cmake -S . -B /src/target/codec2 -G Ninja \
                -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR=aarch64 \
                -DCMAKE_C_COMPILER=aarch64-linux-gnu-gcc \
                -DCMAKE_CXX_COMPILER=aarch64-linux-gnu-g++ \
                -DCMAKE_BUILD_TYPE=Release > /dev/null &&
            ninja -C /src/target/codec2 > /dev/null' >&2
    echo "$lib"
}

# ---- the app -------------------------------------------------------------------------
#
# The framework's build.sh builds a crate app from `apps/` in its own tree. This app is a
# repository of its own whose Cargo.toml points at the framework beside it, so it is built
# here - same container, same target directory, same flags - and the framework's bundler
# is handed the binary, which is the part of that script this app needs.
build_app() {
    echo "== app: cross-building in flipctl-cross ==" >&2
    mkdir -p "$XT" "$CARGO_HOME_DIR"
    # Only the app's directory is mounted, so the shared `protobuf/` at the repository
    # root is mounted on its own: the schema lives outside the app's tree, and the
    # crate's build script cannot walk up to it from here.
    docker run --rm -u "$(id -u):$(id -g)" \
        -v "$HERE:/src" -w /src \
        -v "$HERE/../..:/repo:ro" \
        -v "$XT:/target" -e CARGO_TARGET_DIR=/target \
        -v "$CARGO_HOME_DIR:/cargo" -e CARGO_HOME=/cargo \
        -e RADIOMODEM_PROTO=/repo/protobuf/radio_modem.proto \
        ptt-cross sh -c \
            "cargo build --release --locked --target $TARGET \
                 --manifest-path apps/$APP/Cargo.toml" >&2 || return 1
    echo "$XT/$TARGET/release/pttradio-app"
}

# ---- the bundle ----------------------------------------------------------------------
#
# `bundle.py stage` lays out the AppDir from the app's own manifest; appimagetool packs it
# behind the aarch64 runtime. Both are the framework's, pinned by their tools.lock.
pack() {
    local bin=$1 codec2=$2 version appdir bundle tool runtime
    version=$(git -C "$HERE" describe --always --dirty 2>/dev/null || echo unknown)
    appdir=$OUT/$APP/AppDir
    bundle=$OUT/$APP-aarch64.fap.AppImage
    case "$(uname -m)" in
        aarch64) tool=appimagetool-aarch64 ;;
        *)       tool=appimagetool-x86_64 ;;
    esac
    runtime=$TOOLS/runtime-aarch64

    rm -rf "$appdir"
    mkdir -p "$OUT/tmp"

    echo "== staging in flipctl-bundle ==" >&2
    # The binary is mounted, not baked into the image: the staging container sees the
    # cross build's target directory read-only and copies out of it.
    docker run --rm -u "$(id -u):$(id -g)" \
        -v "$HERE:/src" -w /src -v "$OUT:/out" -v "$XT:/target:ro" \
        flipctl-bundle \
        python3 /src/vendor/flipctl-slint/tools/appimage/bundle.py stage \
            "/src/apps/$APP" "/out/$APP/AppDir" \
            --binary "/target/$TARGET/release/pttradio-app" \
            --version "$version" --repo /src/vendor/flipctl-slint >&2

    # Codec2 rides in the directory AppRun puts first on LD_LIBRARY_PATH. The distro's
    # build has no 450 bit/s mode, so without this `Lowest` cannot start.
    echo "== codec2: into the bundle ==" >&2
    mkdir -p "$appdir/usr/lib/aarch64-linux-gnu"
    cp -a "$codec2" "$appdir/usr/lib/aarch64-linux-gnu/"

    # The mode table. `bundle.py` carries a manifest and an icon from the app's directory,
    # and this is neither: it is the image's data, and the app reads it from $APPDIR.
    # Without it the app starts and says it cannot find its modes.
    echo "== config.json: into the bundle ==" >&2
    cp "$HERE/config.json" "$appdir/config.json"

    echo "== packing $APP-aarch64.fap.AppImage ==" >&2
    rm -f "$bundle"
    # appimagetool reads the bundle back through a shared mmap, which a mount that refuses
    # one (virtiofs with cache=never) fails: it then crashes with the MD5 left unwritten.
    # So it is packed inside the container and copied out, as upstream does.
    SOURCE_DATE_EPOCH=$(git -C "$HERE" log -1 --format=%ct 2>/dev/null || date +%s) \
        docker run --rm --platform linux/amd64 -u "$(id -u):$(id -g)" \
            -v "$HERE:/src" -w /src -v "$OUT:/out" \
            -e SOURCE_DATE_EPOCH -e ARCH=aarch64 -e TMPDIR=/tmp \
            -v "$TOOLS:/tools:ro" \
            flipctl-bundle sh -ec "
                \"\$1\" --appimage-extract-and-run -n --comp zstd \
                    --mksquashfs-opt -Xcompression-level --mksquashfs-opt 19 \
                    --runtime-file \"\$2\" /out/$APP/AppDir /tmp/bundle.AppImage &&
                cp /tmp/bundle.AppImage \"/out/$APP-aarch64.fap.AppImage\"" \
            pack "/tools/$tool" "/tools/$(basename "$runtime")" 2>&1 | sed 's/^/  /' 
    ( cd "$OUT" && sha256sum "$APP-aarch64.fap.AppImage" > "$APP-aarch64.fap.AppImage.sha256" )
    echo "== $(du -h "$bundle" | cut -f1) $bundle ==" >&2
}

# The framework's own images, then this app's: the cross one with protoc added, because
# `radiomodem` compiles its schema in a build script and flipctl links no C library and
# generates nothing, so its image has no protoc to borrow.
image flipctl-cross "$FW/ci/cross.Dockerfile"
image flipctl-bundle "$FW/ci/bundle.Dockerfile"
image ptt-cross "$HERE/ci/cross.Dockerfile"
fetch_tools

codec2=$(build_codec2)
bin=$(build_app)
pack "$bin" "$codec2"

if [ "${1:-}" = --install ]; then
    # flipctl's key for a bundle is `"<folder under ~/Apps>-<bundle stem>"`, so the folder is
    # part of the app's name: `Radio Module/pttradio-aarch64` is the key
    # `Radio Module-pttradio-aarch64`. The copy goes through `cat` because a remote path with
    # a space is one `scp` quoting mistake away from landing in the wrong place.
    echo "== installing on $DEVICE ==" >&2
    ssh "user@$DEVICE" 'mkdir -p "$HOME/Apps/Radio Module"'
    ssh "user@$DEVICE" 'cat > "$HOME/Apps/Radio Module/pttradio-aarch64.fap.AppImage"' \
        < "$OUT/$APP-aarch64.fap.AppImage"
    ssh "user@$DEVICE" 'ls -la "$HOME/Apps/Radio Module/"'
fi
