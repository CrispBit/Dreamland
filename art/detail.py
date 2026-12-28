"""What surfaces have close up, finer than any model's own pictures: fibres, threads, pores, grain, scratches.
`toon.wesl` lays them over a model from near by. Writes assets/detail/close.jpg with all of them, one above the other:
red and green say which way it leans, blue how high it stands.

./dev nix develop .#sound -c python art/detail.py [PREVIEW.png]
"""
import os
import struct
import subprocess
import sys
import zlib

import numpy as np

N = 1024
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
rnd = np.random.default_rng(7)
y, x = np.mgrid[0:N, 0:N] / N


def noise(power, low=1, high=N, seed=0, stretch=(1, 1)):
    """Repeating noise from waves: `power` 0 is all grain, 2 is clouds. Mean 0, spread 1."""
    r = np.random.default_rng(seed)
    f = np.fft.fft2(r.standard_normal((N, N)))
    k = np.fft.fftfreq(N) * N
    d = np.hypot(k[:, None] * stretch[1], k[None] * stretch[0])
    f *= np.where((d >= low) & (d <= high), np.maximum(d, 1) ** -power, 0)
    a = np.fft.ifft2(f).real
    return (a - a.mean()) / a.std()


def strokes(count, length, width, bend, seed, way=None, spread=3.2):
    """Hairs lying over each other, the last on top. Repeats at the edges."""
    r, h = np.random.default_rng(seed), np.zeros((N, N))
    for i in range(count):
        a = r.uniform(0, 6.283) if way is None else way + r.normal() * spread
        n = int(length * r.uniform(.5, 1.4))
        turn = np.cumsum(r.normal(0, bend, n)) + r.normal(0, bend * 6)
        px = r.uniform(0, N) + np.cumsum(np.cos(a + turn))
        py = r.uniform(0, N) + np.cumsum(np.sin(a + turn))
        lift = .35 + .65 * i / count
        for o in np.arange(-width, width + .01, .5):
            q = lift * np.sqrt(max(1 - (o / (width + .5)) ** 2, 0))
            ix, iy = (px - np.sin(a) * o).astype(int) % N, (py + np.cos(a) * o).astype(int) % N
            h[iy, ix] = np.maximum(h[iy, ix], q)
    return h


def soft(h, r):
    k = np.fft.fftfreq(N) * N
    return np.fft.ifft2(np.fft.fft2(h) * np.exp(-2 * (np.pi * r / N) ** 2 * (k[:, None] ** 2 + k[None] ** 2))).real


def wool():
    return soft(strokes(9000, 90, 1.2, .07, 1), .7) + .25 * soft(strokes(1500, 160, .6, .05, 2), .5) + .12 * noise(1, 2, 60, 3)


def denim():
    # Three over one: the warp shows as slanted ridges, each thread a little thick or thin.
    n, k = 64, .035
    u, v = x * n + k * noise(1.4, 1, 40, 4), y * n + k * noise(1.4, 1, 40, 5)
    warp = np.abs(np.sin(np.pi * u))
    over = ((np.floor(v) + np.floor(u)) % 4 != 0)
    along = np.abs(np.sin(np.pi * ((v + np.floor(u)) / 4 % 1)))
    weft = np.abs(np.sin(np.pi * v)) * .55
    return np.where(over, warp ** .6 * (.55 + .45 * along ** .4), weft) + .16 * noise(.6, 40, 400, 6)


def skin():
    # Cells between fine crossing lines, a pore here and there.
    p = np.random.default_rng(8).random((2600, 2))
    d1, d2 = np.full((N, N), 9.0), np.full((N, N), 9.0)
    for a, b in p:
        k = 34
        cy, cx = int(a * N), int(b * N)
        iy, ix = np.arange(cy - k, cy + k) % N, np.arange(cx - k, cx + k) % N
        d = np.hypot((np.arange(-k, k) - a * N % 1)[:, None], (np.arange(-k, k) - b * N % 1)[None]) / N
        g = np.ix_(iy, ix)
        o1, o2 = d1[g], d2[g]
        d2[g] = np.where(d < o1, o1, np.minimum(o2, d))
        d1[g] = np.minimum(o1, d)
    cell = np.clip((d2 - d1) * 170, 0, 1) ** .6
    pores = np.zeros((N, N))
    pores[tuple((np.random.default_rng(9).random((2, 420)) * N).astype(int))] = 1
    pores = soft(pores, 2.6)
    return cell - 1.1 * pores / pores.max() + .18 * noise(1.2, 3, 60, 10)


def concrete():
    pits = np.zeros((N, N))
    pits[tuple((np.random.default_rng(11).random((2, 700)) * N).astype(int))] = 1
    pits = np.clip(soft(pits, 2.2) * 34, 0, 1) + np.clip(soft(np.roll(pits, 311, 0), 4.5) * 60, 0, 1) * .5
    return .55 * noise(1.1, 2, 500, 12) + .35 * noise(.2, 120, 500, 13) - 1.9 * pits


def paint():
    # The skin of a spray gun, and what years of wiping leave.
    fine = strokes(260, 420, .5, .002, 14, spread=1.6, way=.3)
    deep = strokes(26, 200, .9, .004, 15)
    return .5 * noise(.9, 14, 60, 16) - 1.5 * soft(fine, .5) - 2.6 * soft(deep, .7) + .15 * noise(0, 200, 500, 17)


def wood():
    line = noise(1.0, 2, 500, 18, stretch=(.06, 1.0))
    return line + .5 * noise(.5, 60, 500, 19, stretch=(.10, 1.0)) - 1.4 * soft(strokes(420, 60, .8, .004, 20, way=0, spread=.02), .6)


def leather():
    h = noise(1.0, 14, 60, 21)
    return -np.abs(h) ** .7 * 1.4 - .7 * np.abs(noise(1.1, 5, 24, 22)) ** .8 + .12 * noise(.3, 80, 400, 23)


def stone():
    crack = np.abs(noise(1.7, 2, 80, 24)) ** .45
    return .8 * noise(1.35, 2, 500, 25) + .5 * np.minimum(crack, .8) + .25 * noise(.3, 90, 500, 26)


ALL = [wool, denim, skin, concrete, paint, wood, leather, stone]


def png(path, a):
    h, w, c = a.shape
    raw = b"".join(b"\2" + np.diff(np.vstack([np.zeros((1, w * c), np.uint8), a.reshape(h, -1)])[i:i + 2].astype(np.int16), axis=0).astype(np.uint8).tobytes() for i in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def layer(make):
    h = make()
    h = (h - h.mean()) / h.std()
    dx, dy = np.roll(h, -1, 1) - np.roll(h, 1, 1), np.roll(h, 1, 0) - np.roll(h, -1, 0)
    # As steep as each other, whatever they are made of. How strong each shows is up to the shader.
    k = .22 / np.hypot(dx, dy).std()
    lean = [np.clip(.5 - .5 * k * d / np.sqrt(1 + (k * dx) ** 2 + (k * dy) ** 2), 0, 1) for d in (dx, dy)]
    return (np.dstack([*lean, np.clip(.5 + h * .17, 0, 1)]) * 255 + .5).astype(np.uint8)


if __name__ == "__main__":
    pictures = [layer(m) for m in ALL]
    os.makedirs(os.path.join(ROOT, "assets", "detail"), exist_ok=True)
    out = os.path.join(ROOT, "assets", "detail", "close")
    png(out + ".png", np.vstack(pictures))
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", out + ".png", "-q:v", "3", "-pix_fmt", "yuvj444p", out + ".jpg"], check=True)
    os.remove(out + ".png")
    if len(sys.argv) > 1:
        sun = np.array([-.5, .6, .62])
        lit = [np.dstack([np.clip((p[..., 0] / 127.5 - 1) * sun[0] + (p[..., 1] / 127.5 - 1) * sun[1] + sun[2], 0, 1) * 255] * 3).astype(np.uint8)[:480, :480] for p in pictures]
        png(sys.argv[1], np.vstack([np.hstack(lit[:4]), np.hstack(lit[4:])]))
