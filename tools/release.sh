#!/usr/bin/env bash
# Builds the download for Linux into target/release-files: a folder with the game and its assets, packed.
#   ./dev nix develop .#release -c tools/release.sh           with DLSS, as the nightly has it
#   ./dev nix develop .#release -c tools/release.sh windows   for Windows as well, but without DLSS
# NVIDIA's library for Windows only goes with Microsoft's tools, so the nightly's is built on Windows
# (.github/workflows/nightly.yml).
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
RUSTFLAGS="$strip -C link-arg=-Wl,--allow-shlib-undefined -C link-arg=$STDCXX" \
  cargo zigbuild --release --locked -p dreamland --features dlss --target x86_64-unknown-linux-gnu.2.31
cp "$target/x86_64-unknown-linux-gnu/release/dreamland" "$work/linux/Dreamland/"
cp "$DLSS_SDK"/lib/Linux_x86_64/rel/libnvidia-ngx-dlss.so.* "$work/linux/Dreamland/"
cp "$DLSS_SDK/LICENSE.txt" "$work/linux/Dreamland/NVIDIA-DLSS-LICENSE.txt"
cp tools/dlss-notices.txt "$work/linux/Dreamland/NVIDIA-DLSS-NOTICES.txt"
chmod -R u+w "$work/linux/Dreamland"
cp -r assets LICENSE LICENSE-ASSETS.md "$work/linux/Dreamland/"
tar -C "$work/linux" -czf "$out/Dreamland-linux.tar.gz" Dreamland

if [ "${1:-}" = windows ]; then
  RUSTFLAGS="$strip" cargo zigbuild --release --locked -p dreamland --target x86_64-pc-windows-gnu
  cp "$target/x86_64-pc-windows-gnu/release/dreamland.exe" "$work/windows/Dreamland/Dreamland.exe"
  cp -r assets LICENSE LICENSE-ASSETS.md "$work/windows/Dreamland/"
  # zip would add to what is there.
  rm -f "$out/Dreamland-windows.zip"
  (cd "$work/windows" && zip -qr - Dreamland) > "$out/Dreamland-windows.zip"
fi
ls -lh "$out"
