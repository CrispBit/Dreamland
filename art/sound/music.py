"""The fight theme and the air of each place, made from waves and noise. Writes assets/music/*.ogg.

python art/sound/music.py [fight lab jungle]

The theme shares its key and speed (C minor, 174 beats a minute) with Luis Kim's menu song, and nothing
else. Everything is laid on a ring, so tails run over the end into the start and it loops without a seam.
"""
import os
import subprocess
import sys

import numpy as np

from make import SR, T, band, crackle, decay, drive, noise, rng, sweep

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "music")
STEP = 60 / 174 / 4             # a sixteenth
BARS = 64
SIZE = round(BARS * 16 * STEP * SR)


class Ring:
    def __init__(self, n=SIZE):
        self.x = np.zeros((2, n))

    def add(self, at, x, gain=1.0, pan=0.0):
        """Put a sound at a time in seconds, pan -1 to 1."""
        n = self.x.shape[1]
        i = int(round(at * SR)) % n
        for c, g in enumerate((np.cos((pan + 1) * np.pi / 4), np.sin((pan + 1) * np.pi / 4))):
            y = x * g * gain * 1.414
            while len(y):
                k = min(len(y), n - i)
                self.x[c, i:i + k] += y[:k]
                y, i = y[k:], 0
            i = int(round(at * SR)) % n

    def through(self, f):
        """Multiply by a response over frequency, round the ring."""
        n = self.x.shape[1]
        self.x = np.fft.irfft(np.fft.rfft(self.x) * f(np.fft.rfftfreq(n, 1 / SR) + 1e-3), n)
        return self

    def echo(self, steps, back, wet):
        """Ping-pong, darker each time."""
        out, tap = self.x.copy(), self.x
        for k in range(1, 5):
            tap = np.roll(tap[::-1], int(round(steps * STEP * SR)), 1) * back
            tap = np.fft.irfft(np.fft.rfft(tap) / (1 + (np.fft.rfftfreq(tap.shape[1], 1 / SR) / 3800) ** 2), tap.shape[1])
            out = out + tap * wet
        self.x = out
        return self

    def hall(self, size, wet):
        n = self.x.shape[1]
        y = np.fft.rfft(self.x)
        for c in range(2):
            ir = band(noise(size), 250, 6000) * np.exp(-T(size) / (size * .2))
            y[c] *= 1 + wet * np.fft.rfft(ir / np.sqrt((ir ** 2).sum()), n)
        self.x = np.fft.irfft(y, n)
        return self


def low(hz, order=4):
    return lambda f: 1 / np.sqrt(1 + (f / hz) ** (2 * order))


def high(hz, order=2):
    return lambda f: 1 / np.sqrt(1 + (hz / f) ** (2 * order))


def hz(m):
    return 440 * 2 ** ((m - 69) / 12)


def saw(t, f, phase=0.0):
    """Without the harsh fold-back of a plain ramp."""
    p = (np.cumsum(np.broadcast_to(f, t.shape)) / SR + phase) % 1
    d = np.broadcast_to(f, t.shape) / SR
    y = 2 * p - 1
    a, b = p < d, p > 1 - d
    y[a] -= (2 * (p / d) - (p / d) ** 2 - 1)[a]
    q = (p - 1) / d
    y[b] -= (q ** 2 + 2 * q + 1)[b]
    return y


def shape(n, a, r):
    """Up over a seconds, down over the last r."""
    e = np.ones(n)
    i, j = max(int(a * SR), 1), max(int(r * SR), 1)
    e[:i] *= np.linspace(0, 1, i)[:n]
    e[-j:] *= np.linspace(1, 0, j)[-n:]
    return e


# --- the notes --------------------------------------------------------------------
C, Eb, F, G, Ab, Bb = 36, 39, 41, 43, 44, 46
CHORDS = {"Cm": (36, (60, 63, 67)), "Ab": (32, (60, 63, 68)), "Bb": (34, (58, 62, 65)), "G": (31, (59, 62, 67)),
          "Eb": (39, (58, 63, 67)), "Fm": (29, (60, 65, 68))}
FIRST = ["Cm", "Cm", "Ab", "Bb", "Cm", "Cm", "Ab", "G"]
SECOND = ["Ab", "Bb", "Cm", "Eb", "Fm", "Cm", "G", "G"]
# (sixteenth in the phrase, length, note)
TUNE = []
for bar, line in enumerate(("72:6 75:6 79:4 | 77:4 75:4 74:4 70:4", "72:6 75:6 80:4 | 79:4 77:4 74:4 77:4",
                            "79:6 75:6 72:4 | 74:4 75:4 79:4 84:4", "80:6 79:6 77:4 | 74:6 71:6 67:4")):
    at = bar * 32
    for w in line.replace("|", "").split():
        n, d = map(int, w.split(":"))
        TUNE.append((at, d, n))
        at += d
SONG, at = [], 0
for w in "75:12 77:4 77:8 74:8 79:12 77:2 75:2 82:8 79:8 80:12 79:2 77:2 79:6 75:6 72:4 74:8 79:8 83:12 86:4".split():
    n, d = map(int, w.split(":"))
    SONG.append((at, d, n))
    at += d


def chord(bar):
    return CHORDS[(SECOND if 32 <= bar < 48 else FIRST)[bar % 8]]


def kick():
    t = T(.26)
    return drive(sweep(t, 210, 48, .022) * decay(t, .085) * 1.3 + band(noise(.26), 1500, 6000) * decay(t, .004) * .35, 2.2)


def snare(ghost=False):
    t = T(.1 if ghost else .24)
    s = len(t) / SR
    skin = (np.sin(2 * np.pi * 196 * t) + .6 * np.sin(2 * np.pi * 331 * t)) * decay(t, .018 if ghost else .04)
    return drive(skin * .8 + band(noise(s), 1300, 9500)[:len(t)] * decay(t, .02 if ghost else .065) * .75, 1.8)


def hat(long=False):
    t = T(.22 if long else .05)
    return band(noise(len(t) / SR), 7500, 15500)[:len(t)] * decay(t, .06 if long else .012)


def crash():
    t = T(2.2)
    return band(noise(2.2), 3200, 14000) * decay(t, .5, .002)


def rise(steps):
    s = steps * STEP
    k = np.linspace(0, 1, int(s * SR))
    x = noise(s)[:len(k)]
    return (band(x, 400, 2200) * (1 - k) + band(x, 2500, 12000) * k) * k ** 2.2 + np.sin(2 * np.pi * np.cumsum(220 * 2 ** (k * 2)) / SR) * k ** 3 * .25


def fight():
    drums, tops, bass, sub, arp, pad, lead = (Ring() for _ in range(7))
    beat = lambda bar, step: (bar * 16 + step) * STEP
    duck = np.ones(SIZE)                 # everything else breathes with the drums

    def dip(at, depth, over):
        i = int(at * SR)
        k = 1 - depth * np.exp(-T(over * 3) / over)
        j = np.arange(i, i + len(k)) % SIZE
        duck[j] = np.minimum(duck[j], k)

    K, S, Gh = kick(), snare(), snare(True)
    for bar in range(BARS):
        calm, fill = 24 <= bar < 32, bar % 8 == 7
        if calm:
            if bar < 30:
                drums.add(beat(bar, 0), K, .8)
                drums.add(beat(bar, 8), S, .55)
                dip(beat(bar, 0), .5, .09)
            else:                       # a roll that closes in
                for s in range(0, 16, 2 if bar == 30 else 1):
                    drums.add(beat(bar, s), snare(True), .35 + .4 * ((bar - 30) * 16 + s) / 32)
        else:
            for s in ((0, 10) if bar % 2 == 0 else (0, 6, 10)):
                drums.add(beat(bar, s), K, 1.0)
                dip(beat(bar, s), .6, .07)
            for s in (4, 12):
                drums.add(beat(bar, s), S, .92)
                dip(beat(bar, s), .35, .05)
            for s, g in ((7, .26), (9, .20), (15, .24)):
                if rng.random() < .85:
                    drums.add(beat(bar, s), Gh, g)
            if fill:
                for s, g in ((13, .5), (14, .6), (15, .8)):
                    drums.add(beat(bar, s), S, g)
        for s in range(0, 16, 2):
            if not calm or s % 4 == 2:
                tops.add(beat(bar, s), hat(s % 8 == 2 and not calm), (.34 if s % 4 == 2 else .2) * (.8 + .4 * rng.random()), .25)
        if 32 <= bar < 48 or bar >= 56:
            for s in range(0, 16, 4):    # ride
                tops.add(beat(bar, s), band(noise(.4), 5200, 10500) * decay(T(.4), .09), .22, -.35)

        # Bass: three saws rubbing against each other, over a plain low note.
        root, notes = chord(bar)
        line = [(0, 16, 0)] if calm else [(0, 3, 0), (3, 3, 0), (6, 4, 12 if bar % 2 else 0), (10, 4, 0), (14, 2, 7 if bar % 4 == 3 else 12)]
        for s, d, up in line:
            t = T(d * STEP * .96)
            e = shape(len(t), .004, .02)
            f = hz(root + up)
            sub.add(beat(bar, s), np.sin(2 * np.pi * (f if f > 46 else f * 2) * t) * e, .5)
            if calm:
                continue
            body = sum(saw(t, hz(root + 12 + up) * k, p) for k, p in ((.9925, .1), (1, .47), (1.0085, .8)))
            wah = .5 - .5 * np.cos(2 * np.pi * t / (d * STEP) * (2 if s in (0, 10) else 1))
            rich = band(body, 60, 2600) * wah + band(body, 60, 420) * (1 - wah)
            for side in (-1, 1):
                bass.add(beat(bar, s), drive(np.roll(rich, side * 90) * .55, 2.6) * e, .30, side * .45)

        # Arp: chord notes running, brighter as the section goes on.
        if not (32 <= bar < 48):
            order = (0, 1, 2, 1, 3, 2, 1, 2)
            for s in range(16):
                if not calm and bar >= 8 and s % 4 == 3:
                    continue
                n = (*notes, notes[0] + 12)[order[s % 8]] + (12 if s % 16 >= 8 else 0)
                t = T(.2)
                bright = .35 + .4 * ((bar % 8) * 16 + s) / 128
                x = (saw(t, hz(n)) + saw(t, hz(n) * 1.006, .3)) * .5
                x = band(x, 120, 900 + 4200 * bright) * decay(t, .055, .002) + np.sin(2 * np.pi * hz(n + 12) * t) * decay(t, .03) * .25
                arp.add(beat(bar, s), x, .26 if s % 4 else .34, -.5 if s % 2 else .5)
        # Pad.
        if bar >= 16:
            t = T(16 * STEP + .15)
            for n in notes:
                for i, k in enumerate((.994, .998, 1.003, 1.007)):
                    pad.add(beat(bar, 0), saw(t, hz(n) * k, rng.random()) * shape(len(t), .12, .15), .05 if calm else .034, (-.9, -.3, .4, .9)[i])

    def sing(at, d, n, gain, soft=False):
        t = T(d * STEP * .94)
        late = np.clip((t - .14) / .12, 0, 1)
        f = hz(n) * (1 + .0055 * late * np.sin(2 * np.pi * 5.8 * t)) * (1 - .028 * np.exp(-t / .012))
        x = saw(t, f) + saw(t, f * 1.0065, .4) + saw(t, f * .9935, .7) * .8 + np.sign(np.sin(np.pi * np.cumsum(f) / SR)) * .55
        x = np.sin(2 * np.pi * np.cumsum(f) / SR) * 2 + x * .25 if soft else x
        x = drive(band(x, 180, 5200) * .5, 1.7) * shape(len(t), .006, .04) * (.72 + .28 * np.exp(-t / .1))
        for side in (-1, 1):
            lead.add(at, np.roll(x, side * 14), gain * .5, side * .3)

    for start, notes, gain, up in ((8, TUNE, .30, 0), (16, TUNE, .30, 0), (32, SONG, .33, 0), (40, SONG, .33, 0), (48, TUNE, .27, 0), (48, TUNE, .13, 12)):
        for s, d, n in notes:
            sing(beat(start, s), d, n + up, gain)
    for s, d, n in TUNE:                 # a third under the tune the second time, in the key
        scale = [60, 62, 63, 65, 67, 68, 70, 72, 74, 75, 77, 79, 80, 82, 84]
        under = scale[scale.index(n) - 2] if n in scale else n - 4
        sing(beat(16, s), d, under, .15)
    for s, d, n in SONG[:9]:
        if s < 96:
            sing(beat(24, s), d, n, .17, True)
    for bar in range(56, 64):            # short answers over the riff
        for s, up in ((0, 0), (3, 0), (6, 12)):
            for n in chord(bar)[1]:
                sing(beat(bar, s), 2, n + up, .10)
        if bar % 2:
            t = T(8 * STEP)
            lead.add(beat(bar, 8), drive(crackle(8 * STEP, 60)[:len(t)] * 3, 1.5) * decay(t, .25), .16, .5)
    for bar in (0, 8, 16, 32, 40, 48, 56):
        tops.add(beat(bar, 0), crash(), .30, -.2)
    for bar in (8, 32, 48, 64):
        tops.add(beat(bar, -16), rise(16), .20 if bar != 32 else .28)

    lead.echo(3, .42, .55).hall(1.6, .16)
    arp.echo(3, .5, .6).hall(1.2, .12)
    pad.through(low(1900, 2)).through(high(180)).hall(2.0, .3)
    drums.hall(.45, .07)
    bass.through(high(85))
    for r, d in ((bass, 1), (sub, 1), (arp, .6), (pad, 1), (lead, .4)):
        r.x *= 1 - (1 - duck) * d
    # The middle is left a little open: that is where blows land.
    band_ = lambda f: 1 - .22 * np.exp(-(np.log2(f / 2600) / .8) ** 2)
    # How loud each layer is, in LUFS before the last step. The tune sits just under the drums.
    x = 0
    for layer, want in ((drums, -15), (tops, -26), (bass, -20), (sub, -19), (arp, -25), (pad, -27), (lead, -17.5)):
        x = x + layer.x * 10 ** ((want - loudness(layer.x)) / 20)
    r = Ring()
    r.x = x
    return r.through(high(30)).through(band_).x, -14


def lab():
    """Air through old ducts, and machines left on."""
    s = 20
    n = s * SR
    t = np.arange(n) / SR
    r = Ring(n)
    slow = lambda k, p: .5 + .5 * np.sin(2 * np.pi * k * t / s + p)      # whole turns, so it loops
    for side in (-1, 1):
        air = Ring(n)
        air.x[0] = noise(s)
        air.through(lambda f: high(70)(f) * low(380, 1)(f) / np.sqrt(f / 70 + 1))
        x = air.x[0] / air.x[0].std()
        r.add(0, x * (.75 + .25 * slow(3, side)), .55, side * .8)
    for f, g in ((60, .30), (120, .22), (180, .08), (240, .05), (360, .025)):
        r.add(0, np.sin(2 * np.pi * f * t + f) * (.85 + .15 * slow(2, f)), g)
    r.add(0, np.sin(2 * np.pi * 3150 * t) * slow(1, 0) ** 3, .006, .6)
    for at in (3.1, 9.7, 10.0, 16.4):    # a relay, somewhere
        r.add(at, band(noise(.05), 900, 4200) * decay(T(.05), .005), .22, .7)
    return r.hall(2.2, .25).x, -30


def jungle():
    """Wind in big leaves, insects, a few birds a long way off."""
    s = 30
    n = s * SR
    t = np.arange(n) / SR
    r = Ring(n)
    slow = lambda k, p: .5 + .5 * np.sin(2 * np.pi * k * t / s + p)
    for side in (-1, 1):
        for lo, hi, g, k in ((120, 700, .5, 2), (1400, 5200, .16, 5)):
            w = Ring(n)
            w.x[0] = noise(s)
            w.through(lambda f: high(lo, 1)(f) * low(hi, 1)(f) / np.sqrt(1 + f / lo))
            r.add(0, w.x[0] / w.x[0].std() * (.35 + .65 * slow(k, side * k) * slow(k + 1, side)), g, side * .85)
    for f, rate, g, pan, k in ((4300, 38, .05, -.7, 3), (5150, 47, .04, .75, 4), (6300, 23, .025, .1, 5)):
        w = Ring(n)
        w.x[0] = noise(s)
        w.through(lambda q: np.exp(-((q - f) / 160) ** 2))
        r.add(0, w.x[0] / w.x[0].std() * (.5 + .5 * np.sin(2 * np.pi * rate * t)) ** 2 * slow(k, f) ** 1.5, g, pan)
    birds = Ring(n)
    for at, f, kind, pan in ((2.2, 2500, 0, -.8), (2.75, 2500, 0, -.8), (7.9, 1500, 1, .6), (12.4, 3300, 2, .9), (16.1, 2300, 0, .3), (16.6, 2300, 0, .3),
                             (17.1, 2300, 0, .3), (21.5, 1420, 1, -.5), (22.4, 1420, 1, -.5), (26.8, 3500, 2, -.9)):
        if kind == 0:                    # a falling whistle
            u = T(.32)
            x = np.sin(2 * np.pi * np.cumsum(f * (1.15 - .35 * u / .32)) / SR) * shape(len(u), .03, .15)
        elif kind == 1:                  # a low double coo
            u = T(.6)
            x = np.sin(2 * np.pi * np.cumsum(f * .35 * (1 + .08 * np.sin(2 * np.pi * u / .6))) / SR) * np.abs(np.sin(2 * np.pi * u / .6)) ** .8
        else:                            # a trill
            u = T(.5)
            x = np.sin(2 * np.pi * np.cumsum(f * (1 + .12 * np.sin(2 * np.pi * 17 * u))) / SR) * shape(len(u), .05, .2) * (.5 + .5 * np.sin(2 * np.pi * 17 * u + 1))
        birds.add(at, x, .10, pan)
    r.x += birds.hall(2.4, .9).x
    return r.x, -30


def loudness(x):
    """Close to LUFS: weighted, over 0.4 s blocks, quiet ones left out."""
    f = np.fft.rfftfreq(x.shape[1], 1 / SR) + 1e-3
    w = (1 + .585 * f ** 2 / (f ** 2 + 1500 ** 2)) * f ** 2 / (f ** 2 + 38 ** 2)
    y = np.fft.irfft(np.fft.rfft(x) * w, x.shape[1])
    h = int(.4 * SR)
    p = (y[:, :y.shape[1] // h * h].reshape(2, -1, h) ** 2).mean(2).sum(0)
    p = p[p > 1e-7]
    p = p[p > p.mean() * .1]
    return -.691 + 10 * np.log10(p.mean())


def write(name):
    x, want = {"fight": fight, "lab": lab, "jungle": jungle}[name]()
    x = x - x.mean(1, keepdims=True)
    for _ in range(4):                   # up to the level, with the peaks rounded off
        x = x * 10 ** ((want - loudness(x)) / 20)
        x = np.where(np.abs(x) < .6, x, np.sign(x) * (.6 + .34 * np.tanh((np.abs(x) - .6) / .34)))
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "2", "-i", "-", "-c:a", "libvorbis", "-q:a", "6",
                    os.path.join(OUT, name + ".ogg")], input=x.T.astype("<f4").tobytes(), check=True)
    print(f"{name}: {x.shape[1] / SR:.2f} s, {loudness(x):.1f} LUFS, peak {np.abs(x).max():.2f}")


if __name__ == "__main__":
    for n in sys.argv[1:] or ("fight", "lab", "jungle"):
        write(n)
