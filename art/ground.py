"""The four kinds of ground that `ground.wesl` blends: grass, trodden dirt, fallen leaves and rubble.
Writes two pictures to assets/ground/, each with the four stacked from top to bottom:

    color.jpg    what it looks like
    shape.jpg    red and green: which way it leans, blue: how high it stands, for blending

blender -b --python art/ground.py
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from nature import *

N = 2048
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def stones(h, color, count, small, large, seed, tones, sunk=.0009, broken=False):
    """Lay stones into the soil, wrapping at the edges: worn round, or broken with flat faces."""
    r = np.random.default_rng(seed)
    for _ in range(count):
        s = small + r.random() ** 3 * (large - small)
        k = int(s * 1.2) + 1
        yy, xx = np.mgrid[-k:k + 1, -k:k + 1]
        a, flat, power = r.random() * 3.14, 1.1 + .6 * r.random(), 2 + 1.6 * r.random()
        u, v = xx * math.cos(a) + yy * math.sin(a), (yy * math.cos(a) - xx * math.sin(a)) * flat
        d = 1 - (np.abs(u) ** power + np.abs(v) ** power) / s ** power
        if broken:
            turn = np.sort(r.random(6)) * 6.28
            d = 1 - np.max([(xx * math.cos(q) + yy * math.sin(q)) / (s * (.5 + .5 * r.random())) for q in turn], 0)
        inside = d > 0
        x, y = r.integers(N, size=2)
        px, py = (x + xx[inside]) % N, (y + yy[inside]) % N
        lift = (np.minimum(d[inside] * 5, 1) if broken else d[inside] ** .5) * s * sunk + (u[inside] * (r.random() - .5) + v[inside] * (r.random() - .5)) * sunk * .35
        new = h[y, x] + lift
        up = new > h[py, px]
        px, py, new = px[up], py[up], new[up]
        h[py, px] = new
        g = tones[0] + (tones[1] - tones[0]) * r.random()
        warm = 1 + .10 * r.random()
        color[py, px] = np.array([g * warm, g, g * (2 - warm) * .95]) * (.80 + .20 * d[inside][up, None])


def grass():
    big, mid, fine = cloud(N, 1.5, 1, 2), cloud(N, 1.1, 2, 12), cloud(N, .7, 3, 60)
    h = big * .020 + mid * .010 + fine * .004
    soil = ramp(mid * .5 + fine * .5, "#2a2418", "#40371f", "#534628")
    b, which = np.zeros((N, N), np.float32), np.full((N, N), -1, np.float32)
    strokes(b, which, 34000, 70, 2.5, .007, 6)
    gap = which < 0
    old = cloud(N, 1.4, 31, 3)
    blade = ramp(np.clip(which * .75 + old * .4 - .1, 0, 1), "#2b3d1c", "#3d5426", "#55692f", "#70763f", "#8c8250")
    return np.where(gap[..., None], soil, blade), h + np.where(gap, 0, b + .005)


def dirt():
    big, mid, fine = cloud(N, 1.6, 41, 2), cloud(N, 1.3, 42, 8), cloud(N, .8, 43, 50)
    h = big * .030 + mid * .012 + fine * .0035
    c = ramp(np.clip(mid * .5 + fine * .35 + big * .3 - .05, 0, 1), "#46382a", "#66533e", "#836d53", "#998467")
    stones(h, c, 2600, 2, 9, 44, (.36, .56), .0006)
    stones(h, c, 160, 9, 24, 45, (.36, .52), .0005)
    return c, h


def litter():
    """What falls from the trees, on black earth."""
    mid, fine = cloud(N, 1.2, 51, 6), cloud(N, .7, 52, 60)
    h = mid * .018 + fine * .004
    c = ramp(mid * .5 + fine * .5, "#1c1610", "#30271b", "#443725")
    for count, long, wide, rise, seed, tones in (
            (900, 170, 3.0, .006, 53, ("#33281c", "#574836")),                                      # stems
            (3600, 95, 8.5, .008, 54, ("#33281c", "#57442f", "#746043", "#4f4c33")),               # narrow leaves
            (1100, 80, 21., .010, 55, ("#3d2e20", "#624a33", "#7d6849", "#5a4030")),               # broad ones
            (700, 130, 2.0, .008, 56, ("#4a3c2c", "#7b6a52"))):                                    # twigs
        b, which = np.zeros((N, N), np.float32), np.full((N, N), -1, np.float32)
        strokes(b, which, count, long, wide, rise, seed)
        on = which >= 0
        c = np.where(on[..., None], ramp(which, *tones) * (.82 + .36 * fine)[..., None], c)
        h = np.where(on, np.maximum(h, mid * .018) + b * .6 + .002, h)
    return c, h


def rubble():
    big, mid, fine = cloud(N, 1.5, 61, 2), cloud(N, 1.2, 62, 10), cloud(N, .7, 63, 60)
    h = big * .02 + mid * .012 + fine * .004
    c = ramp(mid * .5 + fine * .5, "#4a4438", "#6b6354", "#857c6a")
    stones(h, c, 9000, 3, 15, 64, (.36, .56), .0011, True)
    stones(h, c, 520, 15, 52, 65, (.38, .54), .0007, True)
    c *= (.86 + .28 * fine)[..., None]
    return c, h


def save(name, rows):
    a = np.concatenate(rows[::-1])          # Blender counts rows from the bottom
    img = bpy.data.images.new(name, N, a.shape[0])
    if name == "shape":
        img.colorspace_settings.name = "Non-Color"
    out = np.ones((*a.shape[:2], 4), np.float32)
    out[..., :3] = np.clip(a, 0, 1)
    img.pixels.foreach_set(out.ravel())
    img.file_format = "JPEG"
    img.filepath_raw = os.path.join(ROOT, "assets", "ground", name + ".jpg")
    img.save(quality=88)
    print(f"MODEL ground/{name}: {os.path.getsize(img.filepath_raw) / 1e6:.1f} MB")


if __name__ == "__main__":
    os.makedirs(os.path.join(ROOT, "assets", "ground"), exist_ok=True)
    colors, shapes = [], []
    for make, metres in ((grass, 2.6), (dirt, 2.6), (litter, 2.6), (rubble, 2.6)):
        c, h = make()
        # Low places are darker, as if the light had trouble getting in.
        c = c * np.clip(1 + (h - cloud_blur(h)) * 30, .55, 1.2)[..., None]
        s = relief(h, metres, N)
        lo, hi = np.percentile(h, (1, 99))
        s[..., 2] = np.clip((h - lo) / (hi - lo), 0, 1)
        colors.append(c)
        shapes.append(s)
    save("color", colors)
    save("shape", shapes)
