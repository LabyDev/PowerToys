#!/usr/bin/env bash
# Builds the Linux binary of the bookmark converter into dist/migrate-bookmarks-linux.
#
# Run it on Linux, or from Windows inside WSL:
#   wsl bash tools/migrate-bookmarks/build-linux.sh
#
# The build folder lives outside the repo (Linux and Windows builds would otherwise
# share target/ and keep rebuilding each other's files).
set -euo pipefail

cd "$(dirname "$0")"

# Under WSL, HOME can be inherited from Windows; make sure cargo is on PATH.
if [ -f "$HOME/.cargo/env" ]; then
  source "$HOME/.cargo/env"
fi

target_dir="${CARGO_TARGET_DIR:-$HOME/.cache/migrate-bookmarks-target}"

CARGO_TARGET_DIR="$target_dir" cargo build --release
mkdir -p dist
cp "$target_dir/release/migrate-bookmarks" dist/migrate-bookmarks-linux
echo "Built dist/migrate-bookmarks-linux"
