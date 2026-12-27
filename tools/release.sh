#!/usr/bin/env bash
# Builds the downloads for Linux and Windows into target/release-files: a folder with the game and its assets, packed.
#   ./dev nix develop .#release -c tools/release.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=${RELEASE:-target/release-files}
target=${CARGO_TARGET_DIR:-target}
# In place of what .cargo/config.toml says for Linux: mold cannot link for an older one, and Zig can.
strip="-C strip=symbols"

work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
mkdir -p "$out" "$work"/{linux,windows}/Dreamland

# The oldest glibc it has to start with: that of Debian 11 and Ubuntu 20.04. The libraries here want a newer one, but
# everybody's own are used when it runs.
RUSTFLAGS="$strip -C link-arg=-Wl,--allow-shlib-undefined" \
  cargo zigbuild --release --locked -p dreamland --target x86_64-unknown-linux-gnu.2.31
RUSTFLAGS="$strip" cargo zigbuild --release --locked -p dreamland --target x86_64-pc-windows-gnu
cp "$target/x86_64-unknown-linux-gnu/release/dreamland" "$work/linux/Dreamland/"
cp "$target/x86_64-pc-windows-gnu/release/dreamland.exe" "$work/windows/Dreamland/Dreamland.exe"

for os in linux windows; do
  cp -r assets LICENSE LICENSE-ASSETS.md "$work/$os/Dreamland/"
done
tar -C "$work/linux" -czf "$out/Dreamland-linux.tar.gz" Dreamland
# zip would add to what is there.
rm -f "$out/Dreamland-windows.zip"
(cd "$work/windows" && zip -qr - Dreamland) > "$out/Dreamland-windows.zip"
ls -lh "$out"
