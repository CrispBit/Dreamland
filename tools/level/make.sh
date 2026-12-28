#!/usr/bin/env bash
# Makes the levels that come with the game, and the library of pieces, from the scripts in art/.
# They are only starting points: once made they are changed in Blender, so nothing here overwrites
# a level that is there unless you say --force.
#
#   tools/level/make.sh [pieces|library|lab|outside|playground|practice ...] [--force]
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/../.."
force=(); want=()
for a in "$@"; do [ "$a" = --force ] && force=(--force) || want+=("$a"); done
[ ${#want[@]} -gt 0 ] || want=(library lab outside playground practice)
root=$PWD
mkdir -p .cache/logs levels

pieces() { art/build.sh room machine props work tiles outside; }
make() { # name, script
  local log=.cache/logs/make-$1.log
  if blender -b --python-exit-code 1 --python tools/level/start.py --python "$2" -- "$1" "${force[@]}" >"$log" 2>&1; then
    grep '^LEVEL' "$log"
  else
    grep -E "Error|is there already" "$log" | head -5 >&2; echo "FAILED $1, see $log" >&2; return 1
  fi
}
if [[ " ${want[*]} " == *" pieces "* ]] || [ ! -e .cache/pieces/outside.blend ] || [ ! -e .cache/pieces/lab_door.blend ] || [ ! -e .cache/pieces/tiles.blend ] || [ ! -e .cache/pieces/lab_work.blend ]; then pieces; fi
./level tools
blender() { .cache/level-tools/bin/blender "$@"; }
export BLENDER_USER_RESOURCES=$root/.cache/level
pids=(); bad=0
wait_all() { for p in "${pids[@]}"; do wait "$p" || bad=1; done; pids=(); }
if [[ " ${want[*]} " == *" library "* ]]; then
  for n in walls nature lab; do make "library_$n" tools/level/library.py & pids+=($!); done
  wait_all
fi
for n in "${want[@]}"; do
  case $n in
    pieces|library) ;;
    lab|outside) make "$n" tools/level/places.py & pids+=($!) ;;
    playground|practice) make "$n" tools/level/examples.py & pids+=($!) ;;
    *) echo "unknown: $n" >&2; exit 1 ;;
  esac
done
wait_all; exit $bad
