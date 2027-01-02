#!/usr/bin/env bash
# Let Tauri deploy GTK and WebKit first. Running linuxdeploy over the frozen
# backend would rewrite Python/Qt libraries and dereference their symlinks.
set -euo pipefail
if [[ $# -ne 2 ]]; then
  echo "Usage: $0 TAURI_APPIMAGE OUTPUT_APPIMAGE" >&2
  exit 2
fi

repo=$(cd "$(dirname "$0")/.." && pwd -P)
backend="$repo/dist/sharppy-backend"
test -x "$backend/sharppy-backend"
test -d "$backend/_internal"
launcher=$(realpath -e "$1")
output=$(realpath -m "$2")
[[ "$launcher" != "$output" ]]
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
cd "$stage"
"$launcher" --appimage-extract > /dev/null
test -x squashfs-root/AppRun
test -x squashfs-root/usr/bin/sharppy-reimagined
resources="squashfs-root/usr/lib/SHARPpy Reimagined"
mkdir -p "$resources"
test ! -e "$resources/backend"
cp -a -- "$backend" "$resources/backend"

# Pin both inputs so appimagetool never fetches a rolling runtime at build time.
curl --fail --location --retry 3 --silent --show-error -o appimagetool \
  https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
curl --fail --location --retry 3 --silent --show-error -o runtime \
  https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
sha256sum --check <<'CHECKSUMS'
ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0  appimagetool
2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  runtime
CHECKSUMS
chmod +x appimagetool
ARCH=x86_64 ./appimagetool --appimage-extract-and-run --runtime-file "$stage/runtime" \
  --mksquashfs-opt -processors --mksquashfs-opt 2 squashfs-root "$output"
test -x "$output"
