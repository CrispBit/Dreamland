#!/usr/bin/env bash
# Cut the faces on the damage plates out of the preview renders. Needs ffmpeg.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p assets/portraits
cut() { ffmpeg -v error -y -i "art/previews/$1.png" -vf "crop=iw*$3:iw*$3:iw*$4:ih*$5,scale=256:256:flags=lanczos,eq=brightness=0.05:saturation=1.1" "assets/portraits/$2.png"; }
cut third_head_blank third 0.56 0.24 0.22
cut robot_face robot 0.86 0.07 0.06
cut flyer_face flyer 0.86 0.07 0.06
cut ball_face ball 0.62 0.19 0.10
