"""What a capture would have sounded like: mixes the sounds.txt that `--shoot` leaves behind.

python art/sound/mixdown.py DIR OUT.wav     from the first picture to the last
Prints how loud it is and where it would have distorted, since nothing in the game holds the sum back.
"""
import os
import subprocess
import sys

import numpy as np

from make import SR
from music import loudness

ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets")
MUSIC = ("main-menu", "fight", "lab", "jungle")
cache = {}


def sound(name):
    if name not in cache:
        path = os.path.join(ASSETS, "music" if name in MUSIC else "sounds", name + ".ogg")
        raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "f32le", "-ac", "2", "-ar", str(SR), "-"], capture_output=True, check=True).stdout
        cache[name] = np.frombuffer(raw, "<f4").reshape(-1, 2).T
    return cache[name]


def mix(folder):
    rows = [(int(a), b, c, float(d), float(e)) for a, b, c, d, e in (l.split() for l in open(os.path.join(folder, "sounds.txt")))]
    shots = [r[0] for r in rows if r[1] == "shot"]
    end = rows[-1][0] + 1
    n = int((end / 60 + 4) * SR)
    fx, music, count = np.zeros((2, n)), np.zeros((2, n)), {}
    levels, begun = {}, {}
    for f, what, name, vol, speed in rows:
        i = int(f / 60 * SR)
        if what == "play":
            x = sound(name)
            at = np.arange(0, x.shape[1] - 1, speed)
            x = np.stack([np.interp(at, np.arange(x.shape[1]), c) for c in x]) * vol
            k = min(x.shape[1], n - i)
            fx[:, i:i + k] += x[:, :k]
            count[name] = count.get(name, 0) + 1
        elif what == "start":
            begun.setdefault(name, []).append(f)
        elif what == "level":
            levels.setdefault(name, {})[f] = vol
    for name, at in levels.items():
        x = sound(name)
        curve, now = np.zeros(end + 1), 0
        hold = name not in MUSIC           # hums say nothing while they are steady
        for f in range(end + 1):
            now = at.get(f, now if hold else 0)
            curve[f] = now
        env = np.interp(np.arange(n) / SR * 60, np.arange(end + 1), curve)
        starts = begun.get(name, [0]) + [end + 10 ** 6]
        for a, b in zip(starts, starts[1:]):
            i, j = int(a / 60 * SR), min(int(b / 60 * SR), n)
            if i < j:
                (music if name in MUSIC else fx)[:, i:j] += x[:, np.arange(j - i) % x.shape[1]] * env[i:j]
    if len(shots) < 2:
        return fx, music, count
    # No pictures are taken while a place loads behind a black screen. Leave that time out here too.
    keep, begin = [], shots[0]
    for a, b in zip(shots, [*shots[1:], None]):
        if b is None or b - a > 30:
            keep.append(np.arange(int(begin / 60 * SR), int((a + 2) / 60 * SR)))
            begin = b
    keep = np.concatenate(keep)
    return fx[:, keep], music[:, keep], count


if __name__ == "__main__":
    fx, music, count = mix(sys.argv[1])
    x = fx + music
    over = np.abs(x).max(0) > 1
    print(f"{x.shape[1] / SR:.1f} s   effects {loudness(fx) if fx.any() else -99:.1f}   music {loudness(music) if music.any() else -99:.1f}   all {loudness(x):.1f} LUFS"
          f"   peak {np.abs(x).max():.2f}   distorted {over.mean() * 1000:.2f} ms a second")
    print(" ".join(f"{k}:{v}" for k, v in sorted(count.items(), key=lambda q: -q[1])))
    x = np.clip(x, -1, 1)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "2", "-i", "-", sys.argv[2]], input=x.T.astype("<f4").tobytes(), check=True)
