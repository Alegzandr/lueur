#!/usr/bin/env bash
# Makes the Linux AppImage from a release build (target/release/lueur).
# Usage: package-linux.sh <version> <out dir>
#
# The AppImage is also the update file: an installed copy swaps itself for
# it (crates/lueur-shell/src/update.rs, as the Tauri updater did), so its
# name and shape stay those of the Tauri releases.
#
# linuxdeploy gathers the libraries the binary needs, and leaves out those
# every desktop has (the GPU drivers and Vulkan among them, which the binary
# opens at run time). It is pinned to one release and checked against its
# checksum before it runs. So is the AppImage runtime, the small program at
# the front of every AppImage that mounts it: appimagetool, which linuxdeploy
# calls, would otherwise download the newest one from the internet, unchecked,
# into the file every installed copy updates to.
set -euo pipefail
version=$1
out=$2
root=$(cd "$(dirname "$0")/.." && pwd)

LINUXDEPLOY_URL=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -fsSL -o "$work/linuxdeploy" "$LINUXDEPLOY_URL"
echo "$LINUXDEPLOY_SHA256  $work/linuxdeploy" | sha256sum -c -
chmod +x "$work/linuxdeploy"
curl -fsSL -o "$work/runtime-x86_64" "$RUNTIME_URL"
echo "$RUNTIME_SHA256  $work/runtime-x86_64" | sha256sum -c -

# Without FUSE on the build machine, the tool unpacks itself and runs.
export APPIMAGE_EXTRACT_AND_RUN=1
export LINUXDEPLOY_OUTPUT_VERSION=$version
# The linuxdeploy plugin reads the first, appimagetool itself the second.
export LDAI_RUNTIME_FILE="$work/runtime-x86_64"
export APPIMAGETOOL_RUNTIME_FILE="$work/runtime-x86_64"
(
  cd "$work"
  ./linuxdeploy \
    --appdir "$work/Lueur.AppDir" \
    --executable "$root/target/release/lueur" \
    --desktop-file "$root/packaging/linux/lueur.desktop" \
    --icon-file "$root/packaging/linux/lueur.png" \
    --output appimage
)

mkdir -p "$out"
images=("$work"/Lueur*.AppImage)
if [ "${#images[@]}" -ne 1 ] || [ ! -f "${images[0]}" ]; then
  echo "package-linux.sh: expected one AppImage, found: ${images[*]}" >&2
  exit 1
fi
mv "${images[0]}" "$out/Lueur_${version}_linux_x86_64.AppImage"
