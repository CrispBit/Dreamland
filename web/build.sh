#!/usr/bin/env bash
# Builds the page with the one-on-one part of the game into target/page.
#   ./dev nix develop .#web -c web/build.sh          then: python3 -m http.server -d target/page
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=${PAGE:-target/page}
target=${CARGO_TARGET_DIR:-target}

mkdir -p "$out"/assets/{models/retro,music}

# Twice, as which one it draws with is decided when it is built. The page picks.
make() { # NAME [cargo arguments]
  local name=$1 raw=$target/web-$1.wasm
  shift
  cargo build --locked -p dreamland --target wasm32-unknown-unknown --profile web "$@"
  cp "$target/wasm32-unknown-unknown/web/dreamland.wasm" "$raw"
  wasm-bindgen --target web --no-typescript --out-dir "$out/$name" --out-name dreamland "$raw"
  # Only what every browser has had for years.
  wasm-opt -O2 --strip-debug --strip-producers --enable-{bulk-memory,mutable-globals,nontrapping-float-to-int,reference-types,sign-ext,multivalue} \
    "$out/$name/dreamland_bg.wasm" -o "$out/$name/small.wasm"
  mv "$out/$name/small.wasm" "$out/$name/dreamland_bg.wasm"
}
make webgl
make webgpu --features webgpu

# Only what a fight needs: no story, no levels.
cp -r assets/{fonts,portraits,shaders,sounds} $out/assets/
cp assets/music/{fight,main-menu}.ogg $out/assets/music/
for m in third robot flyer stage stage_platform; do
  cp assets/models/retro/$m.glb $out/assets/models/retro/
  python3 web/smaller.py assets/models/$m.glb $out/assets/models/$m.glb &
done
wait
cp LICENSE* $out/

size() { stat -c %s "$out/$1/dreamland_bg.wasm"; }
version=$(cat "$out"/web*/dreamland_bg.wasm | sha256sum | cut -c1-12)
sed "s/VERSION/$version/g; s/SIZE_GL/$(size webgl)/; s/SIZE_GPU/$(size webgpu)/" web/index.html > "$out/index.html"
du -sh "$out" "$out"/web*
