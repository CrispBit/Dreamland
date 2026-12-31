#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

case $(rustc -vV) in
  *-windows-msvc*) build=build; target=x86_64-pc-windows-msvc ;;
  *) build=zigbuild; target=x86_64-pc-windows-gnu; set -- --target "$target" "$@" ;;
esac

# Patch a private copy of the locked crate, never Cargo's shared registry.
src=$(cargo metadata --locked --format-version 1 --filter-platform "$target" |
  jq -er '.packages[] | select(.name == "winit") | .manifest_path | split("\\") | join("/")' | tr -d '\r')
mkdir -p target
work=$(mktemp -d target/windows.XXXXXXXX)
trap 'rm -r "$work"' EXIT
cp -R "${src%/Cargo.toml}" "$work/winit"
patch --batch --fuzz=0 -d "$work/winit" -p1 < tools/winit-modes.patch
cargo "$build" --locked -p dreamland --config "paths=[\"$work/winit\"]" "$@"
