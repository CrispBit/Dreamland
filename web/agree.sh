#!/usr/bin/env bash
# Does the web page play the same fight as the desktop? Two players can only meet online if it does.
#   ./dev nix develop .#web -c web/agree.sh [fights] [frames]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
fights=${1:-400} frames=${2:-2400}
target=${CARGO_TARGET_DIR:-target}
out=$target/agree
mkdir -p "$out"

cargo run --locked -q --release -p dreamland-fight --example agree -- "$fights" "$frames" > "$out/desktop"
cargo build --locked -q -p dreamland-fight --example agree --target wasm32-unknown-unknown --profile web
cat > "$out/run.mjs" <<'JS'
import { readFileSync } from "node:fs";
const [file, fights, frames] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(readFileSync(file));
for (let i = 0; i < +fights; i++) {
  const sum = BigInt.asUintN(64, instance.exports.probe(i, +frames));
  console.log(`${i} ${sum.toString(16).padStart(16, "0")}`);
}
JS
node "$out/run.mjs" "$target/wasm32-unknown-unknown/web/examples/agree.wasm" "$fights" "$frames" > "$out/web"
differ=$(diff "$out/desktop" "$out/web" | grep -c '^<' || true)
echo "$fights fights of $frames frames: $differ differ between desktop and web"
[ "$differ" = 0 ]
