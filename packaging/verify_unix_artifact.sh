#!/usr/bin/env bash
# Exercise the installed app, bundled backend, and Winter renderer.
set -euo pipefail

if [[ $# -ne 5 ]]; then
  echo "Usage: $0 APP BACKEND VERSION SOUNDING REPORT_DIRECTORY" >&2
  exit 2
fi

app=$1
backend=$2
version=$3
sample=$4
report_directory=$5
test -x "$app"
command=("$app")
if [[ "$app" == *.AppImage ]]; then
  # Run the actual download without FUSE or an installed copy of the DEB.
  command+=(--appimage-extract-and-run)
else
  test -x "$backend"
fi
test -r "$sample"
mkdir -p "$report_directory"

# Run from an empty application data directory, away from source and toolchain.
unset SHARPPY_PYTHON SHARPMOD_CACHE_DIR PYTHONPATH PYTHONHOME
export SHARPMOD_BACKEND=rust
export XDG_CONFIG_HOME="$report_directory/config"
export XDG_DATA_HOME="$report_directory/data"
export XDG_CACHE_HOME="$report_directory/cache"
cd "$report_directory"

if [[ $(uname -s) == Linux ]]; then
  xvfb-run -a dbus-run-session -- "${command[@]}" --desktop-runtime-check "$report_directory/desktop-runtime.json" "$sample"
else
  "$app" --desktop-runtime-check "$report_directory/desktop-runtime.json" "$sample"
fi || { cat "$report_directory/desktop-runtime.json" >&2; exit 1; }

jq -e --arg version "$version" '
  .ok and (.sounding.levelCount >= 2)
  and (.health.app.version == $version and .health.python.sharpmodVersion == $version)
  and (.health.scientificBackend.activeBackend == "rust")
  and (.health.scientificBackend.rustVersion == $version)
  and ((.winter // .views.winter_hd) | .image_bytes > 24 and .width > 0 and .height > 0)
' desktop-runtime.json
