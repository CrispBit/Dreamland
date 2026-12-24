"""Surfaces that repeat, for things built by hand in a level: concrete, planks and paving. Two metres to a
picture.   blender -b --python art/tiles.py"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
import numpy as np

reset()
from nature import cloud, painted, ramp, relief

N, SIZE = 1024, 2.0
yy, xx = np.mgrid[:N, :N] / N


def lines(at, width):
    """1 on a line at each of the positions, running round the edge of the picture."""
    d = np.min([np.minimum(np.abs(at[0] - a), 1 - np.abs(at[0] - a)) for a in at[1]], 0)
    return np.clip(1.5 - d / width, 0, 1)


def concrete():
    big, mid, fine = cloud(N, 1.8, 301, 2), cloud(N, 1.2, 302, 8), cloud(N, .6, 303, 50)
    drip = cloud(N, 1.6, 304, 4, (.3, 1))
    seam = np.maximum(lines((yy, (0, .5)), .0022), lines((xx, (0,)), .0022))
    pit = np.clip((cloud(N, .9, 305, 40) - .72) * 12, 0, 1)
    c = ramp(big * .5 + mid * .3 + fine * .2, "#5d5f5a", "#85877f", "#a3a49b")
    stain = np.clip((drip - .55) * 1.6, 0, .3)[..., None]
    c = c * (1 - stain) + c * np.array([.62, .62, .52]) * stain
    c *= (1 - .55 * seam - .45 * pit)[..., None]
    return painted("tile_concrete", c, relief(big * .004 + mid * .002 + fine * .0008 - seam * .004 - pit * .003, SIZE, N), .9)


def planks():
    n = 10
    row = np.floor(yy * n).astype(int)
    r = np.random.default_rng(311)
    grain = np.zeros((N, N))
    base = cloud(N, 1.45, 312, 3, (1, .012))
    for i in range(n):
        s = row[:, 0] == i
        grain[s] = np.roll(base[s], r.integers(N), 1)
    tone = r.random(n)[row] * .4 + grain * .6
    gap = lines((yy, [i / n for i in range(n)]), .0028)
    ends = np.zeros((N, N))
    for i in range(n):
        ends[row == i] = lines((xx, (r.random(),)), .0016)[row == i]
    old = np.clip((cloud(N, 1.5, 313, 3) - .42) * 2.4, 0, .7)[..., None]
    c = ramp(tone, "#4f3d2d", "#7a624a", "#957d60") * (1 - old) + ramp(tone, "#504a41", "#7d7568", "#999083") * old
    c *= (1 - .8 * np.maximum(gap, ends))[..., None]
    return painted("tile_wood", c, relief(grain * .0016 - np.maximum(gap, ends) * .006, SIZE, N), .85)


def paving():
    """Slabs of different sizes, worn, with moss in the joints."""
    r = np.random.default_rng(321)
    ids, joint = np.zeros((N, N), int), np.zeros((N, N))
    rows = [0, .24, .5, .72]
    for i, y in enumerate(rows):
        s = (yy >= y) & (yy < (rows + [1])[i + 1])
        cuts = sorted((r.random() * .2 + k / 3) for k in range(3))
        ids[s] = (np.searchsorted(cuts, xx[s]) % 3) + i * 3
        joint[s] = lines((xx, cuts), .006)[s]
    joint = np.maximum(joint, lines((yy, rows), .006))
    big, fine = cloud(N, 1.5, 322, 3), cloud(N, .9, 323, 20)
    tone = r.random(12)[ids]
    c = ramp(tone * .45 + big * .3 + fine * .25, "#5b5a53", "#7e7c72", "#9b988b")
    moss = np.clip(joint * 1.2 + (cloud(N, 1.4, 324, 5) - .62) * 3, 0, 1)[..., None]
    c = c * (1 - moss) + ramp(fine, "#2a2f1c", "#434a29", "#5a5f38") * moss
    return painted("tile_stone", c, relief((tone - .5) * .004 + big * .003 + fine * .0014 - joint * .010, SIZE, N), .9)


swatches = []
for i, m in enumerate((concrete(), planks(), paving())):
    ob = box(m.name, (1, 1, 1), (i * 1.5, 0, 0), m, .01)
    swatches.append(ob)
keep("tiles", swatches)
