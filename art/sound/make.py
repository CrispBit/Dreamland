"""Every sound effect, made from noise and sine waves. Writes assets/sounds/*.ogg.

python art/sound/make.py [name ...]
"""
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import numpy as np

SR = 44100
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "sounds")
rng = np.random.default_rng(5)


def T(s):
    return np.arange(int(s * SR)) / SR


def noise(s):
    return rng.standard_normal(int(s * SR))


def band(x, lo, hi, soft=.35):
    """Keep lo..hi Hz, with soft shoulders."""
    f = np.fft.rfftfreq(len(x), 1 / SR) + 1e-3
    g = 1 / (1 + (lo / f) ** (2 / soft)) / (1 + (f / hi) ** (2 / soft))
    return np.fft.irfft(np.fft.rfft(x) * g, len(x))


def decay(t, tau, attack=.001):
    return np.minimum(t / attack, 1) * np.exp(-np.maximum(t - attack, 0) / tau)


def sweep(t, f0, f1, tau):
    """Sine falling from f0 to f1."""
    f = f1 + (f0 - f1) * np.exp(-t / tau)
    return np.sin(2 * np.pi * np.cumsum(f) / SR)


def drive(x, k):
    return np.tanh(x * k) / np.tanh(k)


def mix(*parts):
    n = max(int(at * SR) + len(x) for at, x in parts)
    out = np.zeros(n)
    for at, x in parts:
        i = int(at * SR)
        out[i:i + len(x)] += x
    return out


def room(x, size=.35, wet=.18, tail=.5):
    ir = band(noise(size), 200, 5200) * np.exp(-T(size) / (size * .22))
    ir /= np.sqrt((ir ** 2).sum())
    n = len(x) + len(ir)
    y = np.fft.irfft(np.fft.rfft(x, n) * np.fft.rfft(ir, n), n)
    return np.pad(x, (0, len(ir)))[:n] + y * wet


def moving(x, f0, f1, width=.5, blocks=40):
    """Band of noise whose middle slides from f0 to f1: the body of a whoosh."""
    n = len(x)
    out = np.zeros(n)
    hop = n // blocks
    win = np.hanning(hop * 2)
    for i in range(blocks - 1):
        k = i / (blocks - 1)
        f = f0 * (f1 / f0) ** k
        part = x[i * hop:(i + 2) * hop]
        out[i * hop:(i + 2) * hop] += band(part, f * (1 - width / 2), f * (1 + width)) * win
    return out


def metal(s, base, ratios, tau, seed=1):
    t = T(s)
    r = np.random.default_rng(seed)
    return sum(np.sin(2 * np.pi * base * k * t + r.random() * 6) * np.exp(-t / (tau / (1 + i * .35))) / (1 + i * .5)
               for i, k in enumerate(ratios))


CLANG = (1, 1.52, 2.17, 2.94, 3.71, 5.12, 6.8)


def crackle(s, rate=90, lo=1500, hi=9000):
    """Separate electric snaps, dense at first."""
    x = np.zeros(int(s * SR))
    t = 0
    while t < s:
        i = int(t * SR)
        n = min(int(SR * rng.uniform(.001, .006)), len(x) - i)
        x[i:i + n] += rng.standard_normal(n) * np.exp(-np.linspace(0, 5, n)) * rng.uniform(.3, 1)
        t += rng.exponential(1 / rate) * (1 + 3 * t / s)
    return band(x, lo, hi)


def buzz(s, f, jitter=.03):
    """The hum under the crackle."""
    t = T(s)
    wander = np.cumsum(band(noise(s), 5, 60)) / SR
    p = 2 * np.pi * f * t + wander / (np.abs(wander).max() + 1e-9) * jitter * 100
    return np.sign(np.sin(p)) * .5 + np.sin(p * 2) * .3


def punch(weight):
    """weight 0 to 1: a slap turning into a boom."""
    t = T(.22 + weight * .4)
    body = sweep(t, 190 + 60 * weight, 62 - 22 * weight, .022 + .02 * weight) * decay(t, .05 + .11 * weight)
    slap = band(noise(len(t) / SR), 700, 5200)[:len(t)] * decay(t, .014 + .012 * weight)
    crunch = drive(band(noise(len(t) / SR), 180, 1500)[:len(t)] * decay(t, .035 + .05 * weight), 3)
    x = drive(body * 1.25 + slap * .55 + crunch * (.3 + .35 * weight), 1.6 + weight * 1.4)
    return x + snap(len(t) / SR, .007 + .006 * weight)[:len(t)] * (.42 + .22 * weight)


def snap(s, tau):
    """The crack at the very front of a blow, two in quick succession like skin and then bone."""
    t = T(s)
    x = band(noise(s), 3800, 15500)[:len(t)] * decay(t, tau, .0004)
    late = int(.009 * SR)
    x[late:] += x[:-late] * .55
    return x / np.abs(x).max()


def shock(s, power):
    t = T(s)
    zap = drive(buzz(s, 118) * decay(t, s * .28), 2)
    fall = sweep(t, 5200, 420, .03) * decay(t, .035)
    snaps = drive(crackle(s, 130) * 5, 1.5) * decay(t, s * .4)     # squeezed, or only the peaks would be heard
    return drive(band(zap, 150, 6000) * .7 * power + snaps * .8 + fall * .35, 1.8)


def whoosh(s, f0, f1, peak=.45):
    x = moving(noise(s), f0, f1)
    k = np.linspace(0, 1, len(x))
    env = np.where(k < peak, (k / peak) ** 2, ((1 - k) / (1 - peak)) ** 1.6)
    air = band(noise(s)[:len(x)], 6000, 14000) * env ** 2       # what the ear follows over music
    return x * env + air * np.abs(x * env).max() / np.abs(air).max() * .30


def tone(s, notes, tau, shape=1):
    t = T(s)
    x = sum(np.sin(2 * np.pi * f * t) + .35 * np.sin(4 * np.pi * f * t) + .15 * np.sin(6 * np.pi * f * t) for f in notes)
    return drive(x * decay(t, tau, .004) / len(notes), shape)


def loop(x, fade=.12):
    """Cross the end into the start so it repeats without a click."""
    n = int(fade * SR)
    k = np.sqrt(np.linspace(0, 1, n))
    y = x[:-n].copy()
    y[:n] = y[:n] * k + x[-n:] * k[::-1]
    return y


SOUNDS = {
    "hit_light": lambda: room(punch(.1), .2, .10),
    "hit_medium": lambda: room(punch(.45), .3, .14),
    "hit_heavy": lambda: room(mix((0, punch(1)), (.012, band(noise(.5), 60, 420) * decay(T(.5), .12) * .9)), .6, .22),
    "hit_shock": lambda: room(shock(.34, .8), .25, .12),
    "hit_shock_heavy": lambda: room(mix((0, shock(.62, 1.2)), (0, punch(.8) * .5)), .5, .2),
    "hit_metal": lambda: room(metal(.5, 410, CLANG, .11) * .4 + mix((0, snap(.5, .012) * .9)), .3, .16),
    "swing_light": lambda: whoosh(.17, 900, 2600, .4),
    "swing_medium": lambda: whoosh(.24, 600, 1900, .42),
    "swing_heavy": lambda: mix((0, whoosh(.36, 260, 1300, .45)), (.05, whoosh(.26, 900, 2400, .4) * .4)),
    "jump": lambda: mix((0, whoosh(.2, 420, 1250, .25)), (0, band(noise(.05), 200, 900) * decay(T(.05), .012) * .6)),
    "air_jump": lambda: mix((0, whoosh(.26, 700, 2900, .3)), (0, sweep(T(.2), 260, 620, .08) * decay(T(.2), .06) * .35)),
    "land": lambda: mix((0, sweep(T(.16), 130, 58, .02) * decay(T(.16), .04)), (0, band(noise(.16), 150, 1600) * decay(T(.16), .025) * .5)),
    "land_metal": lambda: mix((0, sweep(T(.2), 150, 60, .02) * decay(T(.2), .05)), (0, metal(.24, 330, CLANG, .035) * .25),
                              (.03, metal(.16, 470, CLANG, .02) * .12)),
    "thud": lambda: room(mix((0, sweep(T(.4), 120, 42, .03) * decay(T(.4), .1)), (0, band(noise(.4), 90, 900) * decay(T(.4), .06) * .7)), .4, .18),
    "dash": lambda: mix((0, band(noise(.2), 300, 2200) * decay(T(.2), .05, .01)), (0, whoosh(.22, 500, 1500, .2) * .7)),
    "step": lambda: band(noise(.07), 180, 1300) * decay(T(.07), .014) + sweep(T(.07), 150, 80, .01) * decay(T(.07), .014) * .6,
    "step_metal": lambda: metal(.12, 520, CLANG, .018) * .3 + band(noise(.12), 300, 2500) * decay(T(.12), .012),
    "dodge": lambda: whoosh(.28, 1500, 500, .3),
    "shield_up": lambda: tone(.3, (392, 588), .09) * .5 + whoosh(.3, 500, 2200, .3) * .6,
    "block": lambda: room(mix((0, metal(.4, 640, (1, 1.5, 2.01, 3.02), .09) * .35), (0, punch(.3) * .6)), .3, .15),
    "perfect": lambda: room(metal(.8, 1180, (1, 1.5, 2, 3, 4.02), .22) * .4 + mix((0, band(noise(.8), 4000, 12000) * decay(T(.8), .015))), .5, .25),
    "shield_break": lambda: room(mix((0, punch(1) * .8), *[(rng.uniform(0, .5), metal(.35, rng.uniform(1400, 4200), (1, 1.7, 2.6), .05, i) * .22)
                                                         for i in range(26)], (0, band(noise(.9), 2500, 11000) * decay(T(.9), .18) * .6)), .7, .3),
    "grab": lambda: mix((0, punch(.15) * .7), (.02, band(noise(.14), 400, 2000) * decay(T(.14), .04, .01) * .6)),
    "tech": lambda: mix((0, whoosh(.2, 600, 1800, .2)), (0, tone(.22, (880, 1320), .05) * .35)),
    "bolt": lambda: room(mix((0, sweep(T(.3), 2600, 300, .06) * decay(T(.3), .09) * .6), (0, shock(.36, .9))), .3, .14),
    "rush": lambda: room(mix((0, shock(.55, .9) * .7), (0, whoosh(.5, 300, 2600, .3) * 1.4)), .4, .16),
    # In: air and pitch run away downwards, a gap, and out again the other way.
    "warp": lambda: room(mix((0, whoosh(.3, 2400, 200, .7)), (0, sweep(T(.3), 900, 60, .1) * decay(T(.3), .14) * .8),
                             (.2, whoosh(.24, 250, 3000, .8) * .9), (.2, sweep(T(.24), 70, 700, .16) * decay(T(.24), .2, .12) * .6)), .5, .24),
    "slam": lambda: room(mix((0, punch(1)), (0, shock(.6, 1.1) * .7), (0, sweep(T(.7), 140, 30, .1) * decay(T(.7), .22)),
                             (.03, band(noise(.5), 90, 1400) * decay(T(.5), .12) * .6)), .6, .22),
    "discharge": lambda: room(mix((0, punch(1) * .7), (0, shock(.9, 1.5)), (0, sweep(T(.7), 700, 40, .12) * decay(T(.7), .2) * .8)), .8, .3),
    "fly_start": lambda: room(mix((0, shock(.4, .8) * .7), (0, sweep(T(.5), 90, 340, .2) * decay(T(.5), .16, .03) * .5), (0, whoosh(.5, 250, 1700, .3))), .4, .15),
    "fly_loop": lambda: loop(band(buzz(1.72, 86, .02), 60, 1400) * .35 + crackle(1.72, 34) * .55 + band(noise(1.72), 200, 900) * .25),
    "rotor_loop": lambda: loop(band(noise(1.72), 120, 1500) * (.35 + .65 * np.maximum(0, np.sin(2 * np.pi * 25 * T(1.72))) ** 3)),
    "hole_loop": lambda: loop(band(noise(1.72), 180, 1100) * (.7 + .3 * np.sin(2 * np.pi * 4 * T(1.72))) + band(buzz(1.72, 55, .02), 40, 500) * .35
                              + crackle(1.72, 16) * .3),
    "charge": lambda: loop(np.sin(2 * np.pi * 220 * T(1.12)) * .25 + band(buzz(1.12, 110), 100, 2600) * .3 + crackle(1.12, 50) * .5),
    "warning": lambda: tone(.16, (740,), .05) * .7,
    "blackout": lambda: room(mix((0, sweep(T(1.2), 620, 36, .3) * decay(T(1.2), .4) * .8), (0, band(buzz(1.0, 60), 40, 900) * decay(T(1.0), .3) * .4)), .6, .25),
    "overload": lambda: room(mix((0, shock(1.1, 1.8)), (0, punch(1)), (.1, sweep(T(1.0), 900, 40, .25) * decay(T(1.0), .3) * .5)), .7, .28),
    "ko": lambda: room(drive(mix((0, punch(1) * 1.4), (0, sweep(T(1.5), 160, 28, .16) * decay(T(1.5), .45)), (0, band(noise(1.5), 80, 2400) * decay(T(1.5), .35, .01) * .8),
                           (.02, whoosh(1.1, 2600, 200, .1) * 1.6)), 1.8), 1.2, .4),
    "respawn": lambda: room(sum(np.pad(tone(.7, (f,), .22), (int(i * .07 * SR), int((3 - i) * .07 * SR))) for i, f in enumerate((392, 494, 587, 784))) * .3, .7, .35),
    "ledge": lambda: mix((0, punch(.05) * .6), (0, metal(.2, 700, CLANG, .03) * .15)),
    "count": lambda: room(tone(.35, (330, 495), .10, 1.5) * .8 + sweep(T(.35), 160, 70, .02) * decay(T(.35), .07) * .7, .4, .2),
    "go": lambda: room(mix((0, tone(1.0, (494, 740, 988), .32, 1.6)), (0, punch(.9) * .7), (0, whoosh(.7, 400, 3000, .15) * .6)), .8, .3),
    "game": lambda: room(mix((0, punch(1)), (0, tone(1.8, (196, 294, 392, 587), .6, 1.8)), (0, sweep(T(1.6), 110, 34, .2) * decay(T(1.6), .5))), 1.4, .4),
    "menu_move": lambda: tone(.09, (660,), .022) * .6,
    "menu_ok": lambda: room(mix((0, tone(.2, (660,), .05)), (.06, tone(.3, (990,), .09))) * .6, .3, .15),
    "menu_back": lambda: mix((0, tone(.12, (520,), .035)), (.05, tone(.16, (390,), .05))) * .6,
    "key": lambda: room(mix(*[(i * .06, metal(.4, f, (1, 2.76, 5.4), .09) * .4) for i, f in enumerate((1760, 2217, 2637))]), .4, .25),
}
# How loud each peaks, so a jab never drowns out a knockout.
LEVEL = {"step": .34, "step_metal": .46, "swing_light": .30, "swing_medium": .38, "swing_heavy": .5, "jump": .32, "air_jump": .4, "land": .4,
         "dash": .34, "dodge": .34, "menu_move": .3, "menu_ok": .45, "menu_back": .4, "fly_loop": .35, "rotor_loop": .3, "hole_loop": .42, "warp": .7, "charge": .32,
         "warning": .35, "shield_up": .66, "ledge": .45, "hit_light": .66, "hit_medium": .8, "bolt": .56, "rush": .52, "hit_shock": .66, "fly_start": .7, "hit_metal": .95, "land_metal": .55, "tech": .45, "grab": .55, "respawn": .4, "count": .55}


def make(name):
    x = SOUNDS[name]()
    if not name.endswith("loop") and name != "charge":
        n = min(len(x), int(.02 * SR))
        x[-n:] *= np.linspace(1, 0, n)
    x = x - x.mean()
    x = x / np.abs(x).max() * LEVEL.get(name, .92)
    return name, x.astype("<f4").tobytes()


def write(item):
    name, data = item
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-", "-c:a", "libvorbis", "-q:a", "5",
                    os.path.join(OUT, name + ".ogg")], input=data, check=True)
    return name


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    with ThreadPoolExecutor(4) as pool:
        done = list(pool.map(write, [make(n) for n in sys.argv[1:] or SOUNDS]))
    print(len(done), "sounds")
