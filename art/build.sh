#!/usr/bin/env bash
# Rebuild every model and preview. Needs Blender 5.1+, curl and unzip.
# room, machine, props, work, tiles and outside are pieces for levels: they go to .cache/pieces, and
# tools/level/make.sh makes the level library from them.
# moves gets the templates the third's animations started from (see art/moves.py). It builds nothing: they may have
# been changed by hand since.
# Usage: art/build.sh [moves|robot|flyer|ball|remote|room|machine|props|work|tiles|ground|outside|stage|stage_platform|third|second ...]   (default: all)
set -euo pipefail
cd "$(dirname "$0")/.."
cache="$PWD/.cache"
export ASSETS="$cache/packs" BLENDER_USER_RESOURCES="$cache/blender"
mkdir -p "$ASSETS" "$BLENDER_USER_RESOURCES" "$cache/logs"

# MPFB goes into a private Blender profile, so your own Blender setup is untouched.
if [ ! -d "$BLENDER_USER_RESOURCES/extensions/blender_org/mpfb" ]; then
  blender --online-mode --command extension install --sync --enable mpfb >"$cache/logs/mpfb.log" 2>&1
fi

fetch() {
  [ -d "$ASSETS/x_$1" ] && return
  curl -sfL --retry 3 -o "$ASSETS/$1.zip" "https://files.makehumancommunity.org/asset_packs/$1/$1_cc0.zip"
  unzip -qo "$ASSETS/$1.zip" -d "$ASSETS/tmp_$1" && mv "$ASSETS/tmp_$1" "$ASSETS/x_$1" && rm "$ASSETS/$1.zip"
}

templates() {
  local one=universal_animation_librarystandard two=universal_animation_library_2standard
  mkdir -p "$ASSETS/moves"
  for n in one two; do
    [ -f "$ASSETS/moves/$n.glb" ] && continue
    curl -sfL --retry 3 -o "$ASSETS/$n.zip" "https://opengameart.org/sites/default/files/${!n}.zip"
    unzip -qp "$ASSETS/$n.zip" '*Godot*Standard.glb' >"$ASSETS/moves/$n.glb" && rm "$ASSETS/$n.zip"
  done
}
if [ "$*" = moves ]; then templates; exit; fi

threads=$(( ($(nproc) + 2) / 3 ))
run() { # name, script, args...
  local name=$1; shift
  if blender -b -t "$threads" --python-exit-code 1 --python "$@" >"$cache/logs/$name.log" 2>&1; then
    grep '^MODEL' "$cache/logs/$name.log" || echo "ok $name"
  else
    echo "FAILED $name, see .cache/logs/$name.log"; return 1
  fi
}
build() {
  case $1 in
    robot|flyer) run "$1" art/robot.py -- "$1" ;;
    ball) run ball art/round.py ;;
    remote) run remote art/remote.py ;;
    ground) run ground art/ground.py ;;
    tiles) run tiles art/tiles.py ;;
    outside)
      # Each part's bake is kept in .cache/bakes, so do them side by side first.
      sed -n '/^PIECES/,/^}/s/^    "\([a-z_]*\)":.*/\1/p' art/kit.py | cat - <(printf 'gate\nnails\nhouse\n') |
        xargs -P 4 -I{} bash -c 'BAKE_ONLY={} threads=4 run "outside_{}" art/outside.py'
      run outside art/outside.py ;;
    stage|stage_platform) run "$1" art/stage.py -- "$1" ;;
    work)
      printf '%s\n' bench instruments rack_a rack_b filing bottles stool tabletop | xargs -P 4 -I{} bash -c 'BAKE_ONLY={} threads=4 run "work_{}" art/lab.py -- work'
      run work art/lab.py -- work ;;
    room|machine|props) run "$1" art/lab.py -- "$1" ;;
    third|second) run "$1" art/characters.py -- "$1" ;;
    *) echo "unknown model: $1"; return 1 ;;
  esac
}
export -f run build; export cache threads

want=("$@"); [ $# -eq 0 ] && want=(third second room machine tiles ground outside stage stage_platform robot flyer ball remote props work)
if [[ " ${want[*]} " == *" third "* || " ${want[*]} " == *" second "* ]]; then
  pids=(); for p in shirts01 pants01 shoes01 hair01 glasses01 gloves01 skins02; do fetch "$p" & pids+=($!); done
  for p in "${pids[@]}"; do wait "$p"; done
fi
printf '%s\n' "${want[@]}" | xargs -P 3 -I{} bash -c 'build {}'
