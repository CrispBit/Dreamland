"""The laboratory where the third wakes up. Blue walls, grey floor, table, red recorder, the machine.

Run one part per process: blender -b --python art/lab.py -- room|machine|props

The pieces go into the level library, and `levels/lab.blend` puts them together. Both are made by
`tools/level/make.sh`.
"""
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *

part = sys.argv[sys.argv.index("--") + 1]
reset()
import nature
from kit import baked
WALL = material("wall_paint", "#4f6f98", 0.75)
WAIN = material("wall_lower", "#36495f", 0.7)
TRIM = material("trim", "#8d9399", 0.5, 0.6)
CONC = material("concrete", "#6b6d70", 0.85)
CEIL = material("ceiling", "#565b62", 0.9)
FRAME = material("frame", "#2b2f35", 0.5, 0.7)
PANEL = material("panel", "#b9bdc0", 0.5)
STEEL = material("steel", "#a3a8ad", 0.3, 0.95)
RUBBER = material("rubber", "#17181a", 0.85)
RED = material("recorder_red", "#8f1d1f", 0.45)
TIP = material("aerial_blue", "#2f49c9", 0.35)
LAMP = material("lamp", "#e9f1ff", 0.3, emit=5)
GLOW = material("energy", "#4f9dff", 0.3, emit=7)
AMBER = material("indicator", "#ffae42", 0.3, emit=5)
GLASS = material("glass", "#a9cfe6", 0.05, alpha=0.18)

W, D, H = 6.0, 4.5, 3.6     # half width, half depth, height
DOOR_W, DOOR_H = 1.3, 2.45  # opening in the -X wall
Rz = lambda a: Matrix.Rotation(math.radians(a), 3, "Z")


BAY, SLAB = 1.32, 3.0        # a bay of wall and a square of floor, both used over and over


def bay(name, kind):
    """One bay of wall, its room side facing -Y, standing on the origin."""
    w, hi = BAY, H - 1.16
    ps = [box("low", (w - .008, .10, .98), (0, .05, .62), WAIN, .008), box("rail", (w, .13, .05), (0, .04, 1.13), TRIM, .008),
          box("kick", (w, .13, .12), (0, .04, .06), FRAME, .008), box("cornice", (w, .18, .14), (0, .03, H - .07), FRAME, .01),
          box("back", (w, .02, H), (0, .12, H / 2), FRAME, 0)]
    if kind != "vent":
        ps.append(box("high", (w - .008, .08, hi), (0, .05, 1.16 + hi / 2), WALL, .008))
    screw = lambda x, z, y=.008: ps.append(rod("screw", (x, y + .004, z), (x, y - .005, z), .011, TRIM, segs=10, bevel=.002))
    for x in (-w / 2 + .10, w / 2 - .10):
        for z in (.20, 1.04, 1.24, 2.35, H - .22):
            screw(x, z, .0 if z < 1.1 else .01)
    if kind == "vent":           # air comes through here, or used to
        a, b = 2.45, 3.15
        ps += [box("high", (w - .008, .08, a - 1.16), (0, .05, (1.16 + a) / 2), WALL, .008), box("high", (w - .008, .08, H - b), (0, .05, (H + b) / 2), WALL, .008)]
        for s in (-1, 1):
            ps += [box("high", (.20, .08, b - a), (s * (w / 2 - .104), .05, (a + b) / 2), WALL, .004), box("jamb", (.05, .11, b - a + .08), (s * .455, .035, (a + b) / 2), TRIM, .008)]
        for z in (a - .015, b + .015):
            ps.append(box("jamb", (.96, .11, .05), (0, .035, z), TRIM, .008))
        for i in range(9):
            ps.append(box("slat", (.88, .012, .075), (0, .045, a + .055 + i * .074), STEEL, .002, rot=Matrix.Rotation(.75, 3, "X")))
    if kind == "wires":          # a junction box and what runs to it
        ps += [box("case", (.30, .09, .42), (.18, -.03, 1.72), PANEL, .012), box("lid", (.26, .02, .38), (.18, -.08, 1.72), PANEL, .008),
               box("catch", (.02, .02, .05), (.30, -.092, 1.72), STEEL, .003)]
        for k in range(4):
            ps.append(rod("gland", (.09 + .06 * k, -.03, 1.93), (.09 + .06 * k, -.03, 1.965), .020, RUBBER, segs=14, bevel=.003))
            ps.append(rod("pipe", (.09 + .06 * k, -.03, 1.95), (.09 + .06 * k, -.03, H - .12), .012, TRIM if k % 2 else STEEL, segs=12))
        for z in (2.3, 2.9):
            ps.append(box("strap", (.28, .02, .03), (.18, -.045, z), FRAME, .003))
        ps.append(cable("lead", [(.10, -.03, 1.51), (.06, -.05, 1.3), (-.12, -.045, 1.16), (-.30, -.04, .8), (-.34, -.045, .14)], .013, RUBBER))
    ps.append(box("rib", (.09, .16, H), (-w / 2, .02, H / 2), TRIM, .012))
    for z in (.3, 1.4, 2.5, 3.3):
        ps.append(rod("bolt", (-w / 2, -.055, z), (-w / 2, -.068, z), .016, STEEL, segs=6, bevel=.003))
    ob = join(ps, name)
    ob["seed"] = {"plain": 1, "vent": 2, "wires": 3, "stained": 4}[kind]
    return baked(ob, 2048, .45, 1.6, nature.indoors)


def slab(name, seed):
    """Nine floor tiles. One kind has a drain."""
    ps = [box("bed", (SLAB, SLAB, .06), (0, 0, -.075), CONC, 0)]
    for i in range(3):
        for j in range(3):
            if seed == 2 and i == j == 1:
                for a, b, c, d in ((.38, 1, -.31, 0), (.38, 1, .31, 0), (.24, .38, 0, -.31), (.24, .38, 0, .31)):
                    ps.append(box("tile", (a - .006, b - .012, .05) if b == 1 else (a, b - .006, .05), (c, d, -.025), CONC, .004))
                ps += [box("well", (.24, .24, .01), (0, 0, -.045), RUBBER, 0)] + [box("bar", (.012, .235, .02), (-.10 + .025 * k, 0, -.014), STEEL, .002) for k in range(9)]
                ps += [box("lip", (.25, .018, .024), (0, s * .117, -.013), STEEL, .002) for s in (-1, 1)] + [box("lip", (.018, .25, .024), (s * .117, 0, -.013), STEEL, .002) for s in (-1, 1)]
                continue
            sunk = (.0, .0025, .001)[(i * 2 + j * seed) % 3]
            ps.append(box("tile", (.988, .988, .05), (i - 1, j - 1, -.025 - sunk), CONC, .005))
    ob = join(ps, name)
    ob["seed"] = seed
    return baked(ob, 2048, .3, 1.6, nature.indoors)


def room():
    rnd = random.Random(12)
    out = []
    def put(src, m):
        ob = bpy.data.objects.new(f"{src.name}_{len(out)}", src.data)       # shared mesh: one copy in the file
        bpy.context.collection.objects.link(ob)
        ob.matrix_world = m
        out.append(ob)
    slabs = [slab("floor_a", 1), slab("floor_b", 2)]
    for i in range(4):
        for j in range(3):
            put(slabs[(i, j) in ((1, 1), (3, 0))], Matrix.Translation((-W + SLAB * (i + .5), -D + SLAB * (j + .5), 0)) @ Matrix.Rotation(math.pi / 2 * rnd.randrange(4), 4, "Z"))
    bays = {k: bay("bay_" + k, k) for k in ("plain", "stained", "vent", "wires")}
    rest = []        # one of a kind, baked together

    def wall(length, m, kinds, gap=None):
        spans = [(-length / 2, length / 2)] if not gap else [(-length / 2, -gap / 2), (gap / 2, length / 2)]
        kinds = iter(kinds)
        for a, b in spans:
            n = round((b - a) / BAY)
            w = (b - a) / n
            for i in range(n):
                put(bays[next(kinds)], m @ Matrix.Translation((a + w * (i + .5), 0, 0)) @ Matrix.Diagonal((w / BAY, 1, 1, 1)))
        if gap:
            for q in (box("above", (gap - .01, .08, H - DOOR_H - .1), (0, .05, (H + DOOR_H + .1) / 2), WALL, .008), box("aboveback", (gap, .06, H - DOOR_H), (0, .13, (H + DOOR_H) / 2), FRAME, 0),
                      box("rib", (.09, .16, H), (-gap / 2, .02, H / 2), TRIM, .012)):
                q.data.transform(m)
                rest.append(q)

    p, s, v, c = "plain", "stained", "vent", "wires"
    wall(2 * W, Matrix.Translation((0, D, 0)), (p, v, s, p, c, p, v, s, p))
    wall(2 * W, Matrix.Translation((0, -D, 0)) @ Matrix.Rotation(math.pi, 4, "Z"), (s, p, v, p, s, c, p, v, p))
    wall(2 * D, Matrix.Translation((W, 0, 0)) @ Matrix.Rotation(-math.pi / 2, 4, "Z"), (p, s, p, v, c, p, s))
    wall(2 * D, Matrix.Translation((-W, 0, 0)) @ Matrix.Rotation(math.pi / 2, 4, "Z"), (s, p, c, p, v, s), gap=1.5)

    top = [box("top", (2 * W + .4, 2 * D + .4, .1), (0, 0, H + .05), CEIL, 0)] + rest
    for x in (-3.6, 0, 3.6):
        top.append(box("beam", (.18, 2 * D, .22), (x - 1.8, 0, H - .11), FRAME, .015))
        for y in (-2.2, 2.2):
            top.append(box("housing", (.36, 2.3, .09), (x, y, H - .12), PANEL, .015))
            for e in (-1, 1):
                top.append(box("end", (.38, .05, .11), (x, y + e * 1.15, H - .125), TRIM, .01))
                top.append(rod("hanger", (x, y + e * .8, H - .08), (x, y + e * .8, H), .012, STEEL, segs=8))
            top.append(box("tube", (.22, 2.1, .02), (x, y, H - .17), LAMP, .004))
    for y, r in ((3.9, .09), (3.66, .055), (3.5, .035)):
        top.append(rod("pipe", (-W, y, H - .38), (W, y, H - .38), r, TRIM, segs=20))
        for x in (-4.5, -1.5, 1.5, 4.5):
            top.append(rod("clamp", (x - .04, y, H - .38), (x + .04, y, H - .38), r + .018, FRAME, segs=20))
            top.append(rod("hanger", (x, y, H - .30), (x, y, H), .010, STEEL, segs=8))
        for x in (-3.0, 3.4):
            top.append(rod("flange", (x - .025, y, H - .38), (x + .025, y, H - .38), r + .035, STEEL, segs=20, bevel=.004))
    # A tray of cable down the other side of the ceiling.
    for e in (-1, 1):
        top.append(box("tray", (2 * W, .012, .07), (0, -3.55 + e * .17, H - .36), STEEL, .002))
    for k in range(24):
        top.append(box("rung", (.03, .34, .010), (-W + .25 + k * .5, -3.55, H - .385), STEEL, .002))
    for k in range(5):
        top.append(cable("run", [(-W + i * 2.0, -3.66 + .055 * k + .025 * math.sin(i * 2.1 + k * 1.7), H - .355 + .008 * math.sin(i + k)) for i in range(7)], .017 + .004 * (k % 3), RUBBER, sides=2, steps=5))
    for x in (-4.5, -1.5, 1.5, 4.5):
        top.append(rod("hanger", (x, -3.72, H - .38), (x, -3.72, H), .008, STEEL, segs=8))
        top.append(rod("hanger", (x, -3.38, H - .38), (x, -3.38, H), .008, STEEL, segs=8))
    # What feeds the machine, across the floor and up the wall.
    for k, (y, r) in enumerate(((0, .030), (.09, .022), (-.08, .018))):
        top.append(cable("feed", [(4.15 + y, 2.45, .03), (4.35 + y, 3.1, r), (4.2 + y * 1.4, 3.8, r), (4.45 + y, 4.32 - .02 * k, r + .01), (4.5 + y, 4.36, .35), (4.5 + y, 4.37, 1.6), (4.5 + y, 4.37, H - .3)], r, RUBBER))
    for z in (.5, 1.5, 2.6):
        top.append(box("clip", (.30, .05, .04), (4.5, 4.38, z), STEEL, .004))
    ob = join(top, "ceiling")
    out.append(baked(ob, 2048, .45, 1.6, nature.indoors))
    keep("lab_room", out)


def machine():
    """The machine the third steps out of. Open side faces +Y. The door is its own node, hinged for animation."""
    ps = []
    P = ps.append
    P(lathe("base", [(0, 0), (.98, 0), (1.0, .03), (1.0, .14), (.93, .22), (.78, .24), (0, .24)], FRAME, segs=64, bevel=.006))
    P(lathe("basering", [(.80, .235), (.90, .225), (.90, .245), (.80, .255), (.80, .235)], GLOW, segs=64))
    P(box("step", (.95, .36, .12), (0, 1.08, .06), FRAME, .02))
    P(box("steptread", (.85, .28, .02), (0, 1.08, .125), RUBBER, .005))
    a0, a1 = 142, 398
    P(lathe("shell", [(.70, .24), (.78, .24), (.78, .95), (.70, .95), (.70, .24)], PANEL, arc=(a0, a1), segs=56, bevel=.008))
    P(lathe("spine", [(.70, .95), (.78, .95), (.78, 2.35), (.70, 2.35), (.70, .95)], PANEL, arc=(222, 318), segs=24, bevel=.008))
    for s, e in ((142, 222), (318, 398)):
        P(lathe("side_glass", [(.73, .95), (.742, .95), (.742, 2.35), (.73, 2.35), (.73, .95)], GLASS, arc=(s, e), segs=20))
    for a in (142, 222, 318, 398):
        t = math.radians(a)
        P(box("post", (.10, .08, 2.12), (.745 * math.cos(t), .745 * math.sin(t), 1.29), STEEL, .012, rot=Rz(a)))
    P(lathe("head", [(0, 2.35), (.80, 2.35), (.86, 2.39), (.86, 2.56), (.74, 2.70), (.46, 2.80), (0, 2.80)], FRAME, segs=64, bevel=.008))
    P(lathe("headring", [(.86, 2.45), (.875, 2.45), (.875, 2.49), (.86, 2.49), (.86, 2.45)], GLOW, segs=64))
    P(lathe("lampring", [(.40, 2.335), (.56, 2.335), (.56, 2.352), (.40, 2.352), (.40, 2.335)], LAMP, segs=48))
    P(box("cradle", (.44, .09, 1.45), (0, -.60, 1.32), RUBBER, .035))
    for z in (.9, 1.35, 1.8):
        P(lathe("rib", [(.60, z), (.70, z), (.70, z + .05), (.60, z + .05), (.60, z)], STEEL, arc=(226, 314), segs=18, bevel=.005))
    for i, a in enumerate((205, 235, 270, 305, 335)):
        t = math.radians(a)
        x, y = math.cos(t), math.sin(t)
        P(cable("feed", [(.62 * x, .62 * y, 2.72), (.98 * x, .98 * y, 2.60), (1.06 * x, 1.06 * y, 1.7),
                         (1.02 * x, 1.02 * y, .8), (.90 * x, .90 * y, .16)], (.045, .03, .06, .03, .045)[i], RUBBER))
        for z in (.95, 1.75):
            P(rod("tie", (1.05 * x, 1.05 * y, z), (1.05 * x, 1.05 * y, z + .05), .068, STEEL, segs=16))
    P(box("console", (.44, .26, .95), (1.18, .58, .475), FRAME, .025, rot=Rz(-28)))
    P(box("desk", (.50, .36, .06), (1.18, .60, .97), PANEL, .015, rot=Rz(-28) @ Matrix.Rotation(-.32, 3, "X")))
    P(box("screen", (.30, .16, .012), (1.165, .575, 1.004), GLOW, .003, rot=Rz(-28) @ Matrix.Rotation(-.32, 3, "X")))
    for k in range(4):
        off = Rz(-28) @ Matrix.Rotation(-.32, 3, "X") @ Vector((-.13 + .085 * k, .125, .034))
        P(box("key", (.05, .035, .018), Vector((1.18, .60, .97)) + off, AMBER if k == 0 else RUBBER, .005,
              rot=Rz(-28) @ Matrix.Rotation(-.32, 3, "X")))
    body = join(ps, "machine")
    weather_bake(body, 2048, wear=.6, noise_scale=3)

    hinge = Vector((.775 * math.cos(math.radians(38)), .775 * math.sin(math.radians(38)), 0))
    ds = [lathe("pane", [(.755, .32), (.768, .32), (.768, 2.29), (.755, 2.29), (.755, .32)], GLASS, arc=(41, 139), segs=24)]
    for z in (.27, 2.29):
        ds.append(lathe("rim", [(.745, z), (.785, z), (.785, z + .055), (.745, z + .055), (.745, z)], STEEL, arc=(39, 141), segs=24, bevel=.005))
    for a in (40, 140):
        t = math.radians(a)
        ds.append(box("stile", (.045, .05, 2.07), (.765 * math.cos(t), .765 * math.sin(t), 1.307), STEEL, .008, rot=Rz(a)))
    t = math.radians(134)
    ds.append(rod("handle", (.83 * math.cos(t), .83 * math.sin(t), 1.1), (.83 * math.cos(t), .83 * math.sin(t), 1.45), .014, RUBBER))
    door = join(ds, "machine_door", origin=hinge)
    weather_bake(door, 512, wear=.5)
    door.parent = body
    keep("lab_machine", [body])


def props():
    t = [box("top", (1.9, .85, .05), (0, 0, .875), FRAME, .010),
         box("edge", (1.92, .87, .022), (0, 0, .842), STEEL, .006)]
    for x in (-.85, .85):
        for y in (-.34, .34):
            t.append(box("leg", (.07, .07, .83), (x, y, .415), PANEL, .010))
            t.append(rod("foot", (x, y, 0), (x, y, .03), .045, RUBBER))
        t.append(box("side", (.045, .62, .07), (x, 0, .22), PANEL, .008))
    t += [box("apron", (1.64, .03, .09), (0, .34, .785), PANEL, .006),
          box("apron", (1.64, .03, .09), (0, -.34, .785), PANEL, .006),
          box("shelf", (1.66, .56, .025), (0, 0, .25), PANEL, .006)]
    table = join(t, "table")
    weather_bake(table, 1024, wear=.9, noise_scale=4)
    keep("lab_table", [table])

    # Drawn as a small red box with two blue-tipped aerials: here, a field tape recorder.
    r = [box("case", (.34, .20, .11), (0, 0, .062), RED, .016), box("lid", (.31, .17, .012), (0, -.005, .120), FRAME, .004),
         box("grille", (.12, .012, .066), (-.085, .100, .062), RUBBER, .004), box("meter", (.07, .010, .035), (.05, .101, .078), AMBER, .003)]
    for k in range(5):
        r.append(box("slat", (.108, .008, .005), (-.085, .108, .038 + .012 * k), STEEL, .001))
    for k in range(4):
        r.append(box("key", (.022, .020, .014), (.010 + .032 * k, .104, .030), PANEL if k else RUBBER, .003))
    for s in (-1, 1):
        r.append(rod("reel", (s * .075, -.005, .126), (s * .075, -.005, .136), .062, STEEL, segs=32, bevel=.002))
        r.append(rod("tape", (s * .075, -.005, .134), (s * .075, -.005, .139), .046 if s < 0 else .034, RUBBER, segs=32))
        r.append(rod("hub", (s * .075, -.005, .136), (s * .075, -.005, .146), .012, PANEL, segs=6))
        r.append(rod("socket", (s * .12, -.085, .11), (s * .123, -.087, .145), .009, FRAME))
        r.append(rod("aerial", (s * .12, -.085, .12), (s * .165, -.105, .43), .003, STEEL, segs=8))
        r.append(ball("tip", (s * .165, -.105, .432), .013, TIP))
        r.append(ball("foot", (s * .14, .07, .006), .010, RUBBER, (1, 1, .6)))
        r.append(ball("foot", (s * .14, -.07, .006), .010, RUBBER, (1, 1, .6)))
    rec = join(r, "recorder")
    weather_bake(rec, 1024, wear=1.0, wear_width=.002, noise_scale=22)
    keep("lab_recorder", [rec])

    # Rounded top, single knob, like the drawings. Local X is the width; hinge at the origin.
    def arch(w, h, r):
        pts = [(0, 0), (w, 0)]
        for i in range(13):
            a = math.pi * i / 12
            pts.append((w / 2 + w / 2 * math.cos(a), h - r + r * math.sin(a)))
        return pts
    up = Matrix.Rotation(math.pi / 2, 4, "X")
    lf = [plate("leaf", arch(1.2, 2.36, .42), .06, PANEL, up, .010),
          plate("inset", [(x * .74 + .155, y * .40 + 1.22) for x, y in arch(1.2, 2.36, .42)], .085, FRAME, up, .008),
          box("kick", (1.0, .075, .28), (.6, 0, .24), STEEL, .006), box("rail", (.86, .08, .07), (.6, 0, .98), STEEL, .01)]
    for s in (-1, 1):
        lf.append(rod("rose", (1.08, 0, 1.02), (1.08, s * .042, 1.02), .036, STEEL, bevel=.003))
        lf.append(rod("neck", (1.08, 0, 1.02), (1.08, s * .085, 1.02), .012, STEEL))
        lf.append(ball("knob", (1.08, s * .095, 1.02), .034, STEEL, (1, .8, 1)))
    leaf = join(lf, "door_leaf")
    weather_bake(leaf, 1024, wear=.8, noise_scale=3)
    leaf.location = (-.6, 0, .02)
    outer, inner = arch(1.5, 2.56, .5), arch(1.22, 2.40, .43)
    bm = bmesh.new()
    rows = []
    for y in (-.13, .13):
        for pts, dx in ((outer, -.75), (inner, -.61)):
            seq = [(pts[1][0], 0)] + pts[2:] + [(0, 0)]
            rows.append([bm.verts.new((x + dx, y, max(z, 0))) for x, z in seq])
    A, B, C, E = rows
    for i in range(len(A) - 1):
        for p, q in ((A, B), (C, E), (A, C), (B, E)):
            bm.faces.new((p[i], p[i + 1], q[i + 1], q[i]))
    for i in (0, -1):
        bm.faces.new((A[i], B[i], E[i], C[i]))
    from common import _finish
    # Square corners between the arch and the rectangular wall opening.
    fr = [_finish(bm, "frame", FRAME, .008)]
    for s in (-1, 1):
        pts = [(s * .76, 2.56), (s * .76, 1.98)] + [(s * .74 * math.cos(math.pi / 2 * i / 8), 2.06 + .49 * math.sin(math.pi / 2 * i / 8)) for i in range(9)]
        fr.append(plate("spandrel", pts, .10, FRAME, up, .004))
    fr.append(box("sill", (1.25, .30, .02), (0, 0, .01), STEEL, .005))
    frame = join(fr, "door_frame")
    weather_bake(frame, 1024, wear=.8, noise_scale=3)
    leaf.parent = frame
    keep("lab_door", [frame])


globals()[part]()
