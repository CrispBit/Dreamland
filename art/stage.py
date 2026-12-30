"""The floating stage: a round platform of old flagstones in a metal rim, on a torn-off piece of rock.

blender -b --python art/stage.py -- stage|stage_platform

Sizes must match crates/fight/src/stage.rs: radius 11, slab 1.2 thick, small platforms radius 2.3.
"""
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
from common import _finish

reset()
from mathutils import noise
from kit import baked
import nature

rnd = random.Random(4)
STONES = [material(f"flag{i}", c, 0.82) for i, c in enumerate(("#5f636c", "#53575f", "#696b70", "#5c5b57"))]
DARK = material("inlay", "#3a3f49", 0.55, 0.35)
METAL = material("rim", "#565d68", 0.38, 0.9)
BRASS = material("brass", "#9c7a3c", 0.35, 0.9)
ROCK = material("rock", "#5d5650", 0.95)
MOSS = material("moss", "#3c4a2c", 0.95)
LIGHT = material("light", "#7fc4ff", 0.3, emit=6)
for m in STONES + [ROCK, MOSS]:
    m["wear"] = 0.0
RADIUS = 11.0


def flag(r0, r1, a0, a1, top, thick, mat, gap=.025, bevel=.018):
    """One curved flagstone."""
    n = max(2, int((a1 - a0) * r1 / .45))
    bm = bmesh.new()
    ring = []
    for r, seq in ((r1, range(n + 1)), (r0, range(n, -1, -1))):
        pad = gap / max(r, .3)
        for i in seq:
            a = a0 + pad + (a1 - a0 - 2 * pad) * i / n
            ring.append(bm.verts.new((r * math.cos(a), r * math.sin(a), top)))
    f = bm.faces.new(ring)
    r = bmesh.ops.extrude_face_region(bm, geom=[f])
    bmesh.ops.translate(bm, vec=(0, 0, -thick), verts=[g for g in r["geom"] if isinstance(g, bmesh.types.BMVert)])
    return _finish(bm, "flag", mat, bevel)


def paving(rings, thick=.12):
    out = []
    for r0, r1, n, mats in rings:
        off = rnd.random() * 6
        a = 0
        cuts = sorted((i + rnd.uniform(-.14, .14)) / n for i in range(n))
        for i in range(n):
            a0, a1 = cuts[i], cuts[(i + 1) % n] + (1 if i == n - 1 else 0)
            # Some have sunk a little. Never higher than the floor the game uses.
            top = -rnd.choice((0, 0, .003, .008))
            out.append(flag(r0 + .02, r1 - .02, off + a0 * math.tau, off + a1 * math.tau, top, thick, rnd.choice(mats)))
    return out


def hull(name, profile, segs, rough, seed, mat, loc=(0, 0, 0), fine=5):
    """A lump of rock from a (radius, height) profile, broken up with noise."""
    pts = smooth_profile(profile, fine)
    bm = bmesh.new()
    rings = []
    for r, z in pts:
        ring = []
        for i in range(segs):
            a = i / segs * math.tau
            p = Vector((r * math.cos(a), r * math.sin(a), z))
            q = p * .42 + Vector((seed, seed * 2.3, 0))
            big = noise.fractal(q, 1.0, 2.0, 5) * rough
            crag = abs(noise.noise(q * 2.6)) * rough * .8
            # Hard layers stand out, soft ones have worn back.
            layer = p.z * 1.1 / rough + 1.3 * noise.noise(q * .7)
            crag += (abs((layer % 1) - .5) * 2 - .5) * rough * .30 + noise.fractal(q * 5, .9, 2.1, 4) * rough * .16
            k = min(1, max(0, (profile[0][1] - z) / .8))
            out = Vector((p.x, p.y, 0)).normalized() if r > 1e-4 else Vector()
            # Noise at the narrow tips must not fold a ring through its own axis.
            offset = max(.02 - r, (big + crag) * k)
            ring.append(bm.verts.new(p + (out + Vector((0, 0, -.35))) * offset + Vector(loc)))
        rings.append(ring)
    for A, B in zip(rings, rings[1:]):
        for i in range(segs):
            bm.faces.new((A[i], B[i], B[(i + 1) % segs], A[(i + 1) % segs]))
    bm.faces.new(rings[-1])
    bm.faces.new(list(reversed(rings[0])))
    return _finish(bm, name, mat, angle=28)


def cliff(m, h):
    """Rock seen from far away: the same stone, in broad layers of light and dark."""
    e = nature.rock(m, h)
    layers, stain = nature._noise(h, (.30, .30, 2.1), 5), nature._noise(h, (1.1, 1.1, .22), 6)
    def color(tone):
        c = h.mix(h.math("MULTIPLY", h.step(layers, .56, .42), .55), e["color"](tone), nature.rgb("#37332f"))
        return h.mix(h.math("MULTIPLY", h.step(stain, .54, .68), .35), c, nature.rgb("#85807a"))
    return {"height": h.math("ADD", e["height"], h.math("MULTIPLY", layers, .10)), "color": color}


ISLET = 2.6      # radius they are made at


def islet(name, seed, segs=220, rings=120):
    """Ground torn out of somewhere: a lip of turf, layered cliffs under it, and a root of rock."""
    bm = bmesh.new()
    rnd = random.Random(seed + 40)
    lean = Vector((rnd.uniform(-.5, .5), rnd.uniform(-.5, .5), 0))
    deep = ISLET * rnd.uniform(1.25, 1.7)
    at = lambda *p: Vector(p) + Vector((seed * 9.1, seed * 4.7, seed * 2.9))
    rows = []
    for j in range(rings + 1):
        t = j / rings
        row = []
        for i in range(segs):
            a = i / segs * math.tau
            c, n = math.cos(a), math.sin(a)
            # Not round: bays and headlands.
            coast = ISLET * (1 + .20 * noise.noise(at(c * .9, n * .9, 0)) + .10 * noise.noise(at(c * 2.6, n * 2.6, 5)))
            if t < .25:                                  # the top, out from the middle
                k = t / .25
                r = coast * k
                z = .30 * (1 - k * k) + .16 * noise.fractal(at(c * r * .7, n * r * .7, 9), 1, 2, 4) * (1 - k ** 6) - .05 * k ** 10
            else:                                        # down the cliff to the root
                k = (t - .25) / .75
                z = -.05 - deep * k ** 1.15
                # A thick lip of earth held by roots, then the rock set back under it.
                under = min(max((k - .05) / .07, 0), 1)
                body = (1 - k) ** .55 * (1 - .24 * under * under * (3 - 2 * under) - .10 * k)
                # Hard layers stand out, soft ones have worn back.
                layer = z * 1.5 + 1.5 * noise.noise(at(c * 1.1, n * 1.1, z * .8))
                step = abs((layer % 1) - .5) * 2
                cliff = min(k * 9, 1) * (.25 + .75 * under)
                r = coast * body * (1 + .06 * cliff * (step - .5))
                p = at(c * r * .9, n * r * .9, z * .38)
                r += cliff * body ** .4 * (.62 * noise.fractal(p * 1.1, 1, 2, 3) - .42 * abs(noise.noise(p * 2.3)) + .13 * noise.fractal(p * 5, .9, 2.1, 4))
                r = max(r, .02)
            row.append(bm.verts.new((c * r + lean.x * max(-z, 0) * .35, n * r + lean.y * max(-z, 0) * .35, z)))
        rows.append(row)
    for A, B in zip(rows, rows[1:]):
        for i in range(segs):
            bm.faces.new((A[i], B[i], B[(i + 1) % segs], A[(i + 1) % segs]))
    bm.faces.new(rows[-1])
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=.004)
    ob = _finish(bm, name, ROCK, angle=40)
    mod = ob.modifiers.new("thin", "DECIMATE")
    mod.ratio = .16
    apply_modifiers(ob)
    ob["seed"] = seed + 1
    return ob


def stage():
    parts = paving([
        (1.55, 2.75, 8, STONES), (2.75, 3.85, 12, STONES),
        (4.15, 5.5, 16, STONES), (5.5, 6.7, 20, STONES), (6.7, 7.5, 24, STONES[:2]),
        (7.72, 9.1, 26, STONES), (9.1, 10.3, 30, STONES),
    ])
    # Dark metal bands between the rings, and a plate in the middle.
    parts += [lathe("bed", [(0, -.10), (10.5, -.10), (10.5, -.4), (0, -.4)], DARK, segs=128),
              lathe("band1", [(3.87, -.2), (3.87, -.006), (4.13, -.006), (4.13, -.2), (3.87, -.2)], METAL, segs=128, bevel=.01),
              lathe("band2", [(7.52, -.2), (7.52, -.006), (7.70, -.006), (7.70, -.2), (7.52, -.2)], METAL, segs=128, bevel=.01),
              lathe("eye", [(0, -.004), (.55, -.004), (.60, -.02), (.72, -.02), (.77, -.004), (1.5, -.004), (1.5, -.2), (0, -.2)], METAL, segs=96, bevel=.006),
              lathe("eye_ring", [(.93, -.05), (.93, -.001), (1.0, -.001), (1.0, -.05), (.93, -.05)], BRASS, segs=96)]
    for i in range(8):
        a = i / 8 * math.tau
        m = Matrix.Rotation(a, 4, "Z") @ Matrix.Translation((1.22, 0, -.006))
        parts.append(plate("tick", [(-.13, 0), (0, .05), (.13, 0), (0, -.05)], .012, BRASS, m, .002))
    # The rim: what the ledge is made of. Its outer face stands at the edge the game uses.
    rim = [(10.32, -.3), (10.32, 0), (10.86, 0), (RADIUS, -.10), (RADIUS, -.22), (10.93, -.26), (10.93, -.40),
           (RADIUS, -.44), (RADIUS, -.86), (10.8, -1.05), (10.45, -1.2), (10.32, -1.2)]
    parts.append(lathe("rim", rim + [rim[0]], METAL, segs=160, bevel=.012))
    for i in range(32):
        a = i / 32 * math.tau
        r = Matrix.Rotation(a, 4, "Z")
        parts.append(box("clamp", (.16, .34, .58), (0, 0, 0), DARK, .02, rot=None))
        parts[-1].data.transform(r @ Matrix.Translation((RADIUS - .055, 0, -.65)))
        parts.append(rod("bolt", (0, 0, 0), (0, 0, .012), .035, BRASS, segs=10, bevel=.004))
        parts[-1].data.transform(r @ Matrix.Translation((10.6, 0, -.004)))
    rock = [hull("rock", [(10.5, -1.0), (10.2, -1.7), (8.6, -3.1), (6.4, -5.0), (4.2, -7.2), (2.0, -9.6), (.5, -11.6)], 260, 1.05, 3, ROCK, fine=16)]
    # Pillars of rock that hang lower, and moss where the rim holds the rain.
    for i in range(9):
        a, r = rnd.random() * math.tau, rnd.uniform(3, 7.8)
        z = -2.4 - (8 - r) * .55
        rock.append(hull("spur", [(1.3, 0), (1.15, -.8), (.7, -2.4), (.12, -rnd.uniform(3.4, 5.6))], 26, .35, i * 3.7, ROCK,
                         (r * math.cos(a), r * math.sin(a), z)))
    glow = [lathe("lamp", [(10.925, -.385), (10.965, -.37), (10.965, -.29), (10.925, -.275)], LIGHT, segs=160)]
    top = join(parts, "stage_top")
    top = baked(top, 4096, .8, 1.6, nature.flagstone, .012)
    under = join(rock, "stage_rock")
    under = baked(under, 4096, 0, .8, cliff)
    lamp = join(glow, "stage_light")
    # Other pieces of the same ground, far off: a few shapes, turned and sized differently.
    kinds = [baked(islet(f"islet_{k}", k), 2048, 0, 1.2, cliff) for k in range(3)]
    far, turn = [], random.Random(9)
    for i in range(11):
        a = i / 11 * math.tau + rnd.uniform(-.2, .2)
        d, s, z = rnd.uniform(55, 130), rnd.uniform(2.5, 8), rnd.uniform(-22, 16)
        o = bpy.data.objects.new(f"islet{i}", kinds[i % 3].data)
        bpy.context.collection.objects.link(o)
        o.location = (d * math.cos(a), d * math.sin(a), z)
        o.rotation_euler = (turn.uniform(-.06, .06), turn.uniform(-.06, .06), turn.random() * 6)
        o.scale = (s / ISLET,) * 3
        far.append(o)
    for o in kinds:
        bpy.data.objects.remove(o)
    return [top, under, lamp, *far]


def platform():
    R = 2.3
    parts = paving([(.62, 1.35, 7, STONES), (1.35, 2.02, 12, STONES)], .07)
    parts += [lathe("bed", [(0, -.05), (2.05, -.05), (2.05, -.12), (0, -.12)], DARK, segs=80),
              lathe("eye", [(0, -.004), (.58, -.004), (.58, -.1), (0, -.1)], METAL, segs=64, bevel=.006)]
    rim = [(2.04, -.12), (2.04, 0), (2.24, 0), (R, -.05), (R, -.09), (2.27, -.10), (2.27, -.15), (R, -.16), (R, -.21),
           (2.1, -.30), (1.2, -.42), (.7, -.62), (0, -.66), (0, -.12)]
    parts.append(lathe("rim", rim, METAL, segs=96, bevel=.008))
    for i in range(6):
        r = Matrix.Rotation(i / 6 * math.tau, 4, "Z")
        rib = plate("rib", [(.62, -.60), (2.2, -.27), (2.2, -.20), (.62, -.40)], .06, DARK, r @ Matrix.Rotation(math.pi / 2, 4, "X"), .008)
        parts.append(rib)
    top = join(parts, "platform_top")
    weather_bake(top, 2048, wear=.9, grime=.9, wear_width=.008, noise_scale=3)
    lamp = join([lathe("lamp", [(2.265, -.148), (2.29, -.14), (2.29, -.11), (2.265, -.102)], LIGHT, segs=96),
                 lathe("jet", [(0, -.665), (.42, -.655), (.42, -.63)], LIGHT, segs=48)], "platform_light")
    return [top, lamp]


which = sys.argv[-1]
obs = stage() if which == "stage" else platform()
export(which, obs)
studio(floor=False, bg="#8fa4c0", strength=.8)
if which == "stage":
    area_light((12, -14, 18), (0, 0, 0), 9000, 6, "#ffe2bd")
    shot("stage", (0, -26, 11), (0, 0, -1.5), 40, (1600, 900))
    shot("stage_under", (4, -30, -9), (0, 0, -3), 40, (1600, 900))
    o = next(o for o in obs if o.name == "islet3")
    o.location, o.rotation_euler, o.scale = (0, 0, 40), (0, 0, 0), (1, 1, 1)
    area_light((6, -8, 46), (0, 0, 40), 2500, 3, "#ffe2bd")
    shot("stage_islet", (0, -13, 40.6), (0, 0, 38.6), 50, (1200, 900))
    shot("stage_floor", (3, -13, 2.6), (0, 0, 0), 35, (1600, 900))
else:
    area_light((3, -4, 5), (0, 0, 0), 700, 2, "#ffe2bd")
    shot("stage_platform", (0, -6.5, 1.8), (0, 0, -.2), 50, (1200, 700))
