#!/usr/bin/env bash
# Builds the page with the whole game into target/page.
#   ./dev nix develop .#web -c web/build.sh          then: python3 -m http.server -d target/page
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=${PAGE:-target/page}
target=${CARGO_TARGET_DIR:-target}

mkdir -p "$out"/assets/{models,levels,ground,detail,music}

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

cp art/textures/crispbit.svg "$out/assets/"
cp -r assets/{fonts,portraits,saves,shaders,sounds,stages} $out/assets/
cp assets/music/*.ogg $out/assets/music/
# The page only gets a level when somebody goes there, but it still has to be small enough to wait for.
small() { python3 web/smaller.py "assets/$1" "$out/assets/$1"; }
for m in third second robot flyer ball remote stage stage_platform; do
  small models/$m.glb &
done
for l in lab outside practice; do
  small levels/$l.glb &
done
for g in ground/color ground/shape detail/close; do small $g.jpg & done
# One at a time, or a mistake in one would go unnoticed.
for j in $(jobs -p); do wait "$j"; done
cp LICENSE* $out/

size() { stat -c %s "$out/$1/dreamland_bg.wasm"; }
version=$(cat "$out"/web*/dreamland_bg.wasm "$out"/assets/crispbit.svg | sha256sum | cut -c1-12)
sed "s/VERSION/$version/g; s/SIZE_GL/$(size webgl)/; s/SIZE_GPU/$(size webgpu)/" web/index.html > "$out/index.html"
du -sh "$out" "$out"/web*
