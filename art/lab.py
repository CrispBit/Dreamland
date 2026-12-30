"""The laboratory where the third wakes up. Blue walls, grey floor, table, red recorder, the machine.

Run one part per process: blender -b --python art/lab.py -- room|machine|props|work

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
WALL = material("wall_paint", "#5d7a9b", 0.75)
WAIN = material("wall_lower", "#33434f", 0.7)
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
OUT_ = material("lamp_dead", "#8d9296", 0.35)
AMBER = material("indicator", "#ffae42", 0.3, emit=5)
GLASS = material("glass", "#a9cfe6", 0.05, alpha=0.18)

W, D, H = 6.0, 4.5, 3.6     # half width, half depth, height
DOOR_W, DOOR_H = 1.3, 2.45  # opening in the -X wall
Rz = lambda a: Matrix.Rotation(math.radians(a), 3, "Z")


DEAD = ((-3.6, 2.2), (3.6, -2.2))        # lights nobody has changed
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
            top.append(box("tube", (.22, 2.1, .02), (x, y, H - .17), OUT_ if (x, y) in DEAD else LAMP, .004))
    for y, r in ((3.9, .09), (3.66, .055), (3.5, .035)):
        top.append(rod("pipe", (-W, y, H - .38), (W, y, H - .38), r, TRIM, segs=20))
        for x in (-4.5, -1.5, 1.5, 4.5):
            top.append(rod("clamp", (x - .04, y, H - .38), (x + .04, y, H - .38), r + .018, FRAME, segs=20))
            top.append(rod("hanger", (x, y, H - .38), (x, y, H), .010, STEEL, segs=8))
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
    desk = Vector((1.18, .60, .97))
    tilt = Rz(-28) @ Matrix.Rotation(-.32, 3, "X")
    P(box("desk", (.50, .36, .06), desk, PANEL, .015, rot=tilt))
    P(box("screen", (.30, .16, .012), desk + tilt @ Vector((0, -.038, .034)), GLOW, .003, rot=tilt))
    for k in range(4):
        off = tilt @ Vector((-.13 + .085 * k, .125, .034))
        P(box("key", (.05, .035, .018), desk + off, AMBER if k == 0 else RUBBER, .005, rot=tilt))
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
    for z in (1.12, 1.43):
        ds.append(rod("mount", (.76 * math.cos(t), .76 * math.sin(t), z), (.83 * math.cos(t), .83 * math.sin(t), z), .012, STEEL))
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


def work():
    """What somebody worked with here, for years. Each stands on the origin with its back to a wall at +Y."""
    rnd = random.Random(5)
    PAPER = material("paper", "#c9c2ae", 0.9)
    INK = material("ink", "#4a4d55", 0.9)
    CARD = material("card", "#8b6f4e", 0.9)
    TAPE = material("tape", "#b59a63", 0.6)
    WOOD = material("bench_wood", "#7a5c3e", 0.7)
    GREY = material("instrument", "#6e7672", 0.55)
    DARK = material("instrument_dark", "#25292c", 0.5)
    GREEN = material("bottle", "#4b6152", 0.45, .3)
    TIN = material("tin", "#7d8184", 0.35, .9)
    SCOPE = material("scope", "#6fe0a8", 0.3, emit=2.2)
    WARM = material("bulb", "#ffd9a0", 0.3, emit=9)
    SPINES = [material(f"binder_{i}", c, .75) for i, c in enumerate(("#5d3a34", "#3d4f45", "#3b4a5e", "#7a6a45", "#4a4a4c", "#77705f"))]
    out = []
    up = Matrix.Rotation(math.pi / 2, 4, "X")

    def binders(ps, x0, x1, y, z, gap=.12):
        """A row of binders, one here and there taken out or leaning."""
        x = x0
        while x < x1 - .08:
            w, h = rnd.uniform(.035, .075), rnd.uniform(.27, .315)
            if rnd.random() < gap:
                x += rnd.uniform(.05, .12)
                continue
            lean = -.16 if rnd.random() < .10 else 0
            m = SPINES[rnd.randrange(6)]
            center = y + rnd.uniform(-.012, .012)
            ps.append(box("binder", (w, .24, h), (x + w / 2 + abs(lean) * h / 2, center, z + h / 2 + .002), m, .004, rot=Matrix.Rotation(-lean, 3, "Y") if lean else None))
            if not lean:
                ps.append(box("label", (w * .62, .003, .085), (x + w / 2, center - .121, z + h * .68), PAPER, .0))
            x += w + .004 + abs(lean) * h
        return x

    def carton(ps, x, y, z, w, d, h, turn=0):
        R3 = Rz(turn)
        at_ = lambda a, b, c: Vector((x, y, z)) + R3 @ Vector((a, b, c))
        ps.append(box("carton", (w, d, h), at_(0, 0, h / 2), CARD, .006, rot=R3))
        ps.append(box("strip", (w * 1.004, .05, .002), at_(0, 0, h + .001), TAPE, 0, rot=R3))
        ps.append(box("strip", (.002, .05, h * .3), at_(w / 2 + .001, 0, h * .86), TAPE, 0, rot=R3))
        ps.append(box("label", (w * .34, .002, h * .3), at_(-w * .2, -d / 2 - .001, h * .55), PAPER, 0, rot=R3))

    def reels(ps, x, y, z, n, r=.09):
        """Tins of tape, one on the other."""
        for i in range(n):
            o = Vector((x + rnd.uniform(-.006, .006), y + rnd.uniform(-.006, .006), z + .021 * i))
            ps.append(rod("tin", o, o + Vector((0, 0, .019)), r, TIN if rnd.random() < .7 else SPINES[2], segs=32, bevel=.003))

    def sheets(ps, x, y, z, n, spread=.05, turn=0):
        for i in range(n):
            R3 = Rz(turn + rnd.uniform(-24, 24) * (n > 1))
            c = Vector((x + rnd.uniform(-spread, spread), y + rnd.uniform(-spread, spread) * .6, z + .0012 * (i + 1)))
            ps.append(box("sheet", (.21, .297, .001), c, PAPER, 0, rot=R3))
            for k in range(9):
                w = rnd.uniform(.09, .165)
                ps.append(box("line", (w, .003, .0006), c + R3 @ Vector(((w - .165) / 2, .115 - .026 * k, .0006)), INK, 0, rot=R3))

    def finish(ps, name, size=1024, wear=.7, scale=5):
        only = os.environ.get("BAKE_ONLY")
        if only in (None, name):
            ob = baked(join(ps, name), size, wear, scale, None)
            ob.data.name = name + ".001"  # lab.blend links these exact names, even on a cold bake.
            out.append(ob)
        else:
            for o in ps:
                bpy.data.objects.remove(o)

    def rack(name, seed):
        """Open steel shelves, 1.5 m wide."""
        rnd.seed(seed)
        ps = []
        w, d, h = 1.5, .42, 2.02
        for sx in (-1, 1):
            for sy in (0, 1):
                ps.append(box("post", (.035, .035, h), (sx * (w / 2 - .018), -.03 - sy * (d - .035), h / 2), GREY, .003))
            ps += [rod("brace", (sx * (w / 2 - .018), -.04, .2), (sx * (w / 2 - .018), -d + .01, .95), .006, STEEL, segs=8), rod("brace", (sx * (w / 2 - .018), -d + .01, .2), (sx * (w / 2 - .018), -.04, .95), .006, STEEL, segs=8)]
        levels = (.12, .58, 1.04, 1.50, 1.98)
        for z in levels:
            ps.append(box("shelf", (w - .02, d, .022), (0, -.03 - (d - .035) / 2, z), GREY, .003))
            ps.append(box("lip", (w - .02, .012, .04), (0, -.03 - d + .024, z - .008), GREY, .003))
        y = -.24
        if seed == 1:
            carton(ps, -.45, y, levels[0] + .012, .48, .34, .30, 2)
            carton(ps, .22, y, levels[0] + .012, .52, .34, .27, -3)
            x = binders(ps, -.70, .30, y, levels[1] + .011)
            reels(ps, .52, y, levels[1] + .011, 9)
            binders(ps, -.70, .70, y, levels[2] + .011, .05)
            for i in range(5):
                reels(ps, -.58 + .2 * i, y, levels[3] + .011, (7, 11, 4, 9, 2)[i])
            carton(ps, .52, y, levels[3] + .011, .30, .30, .22, 8)
            carton(ps, -.30, y, levels[4] + .011, .55, .36, .28, -4)
            sheets(ps, .35, y, levels[4] + .011, 6, .03)
        else:
            binders(ps, -.70, .05, y, levels[3] + .011, .2)
            carton(ps, .42, y, levels[3] + .011, .42, .32, .26, -6)
            for i, (r, h2) in enumerate(((.06, .17), (.045, .20), (.07, .13), (.05, .18), (.06, .15), (.045, .12))):
                x = -.60 + .17 * i
                ps.append(rod("jar", (x, y, levels[2] + .012), (x, y, levels[2] + .012 + h2), r, SPINES[3] if i % 3 == 0 else DARK if i % 3 == 1 else TIN, segs=24, bevel=.006))
                ps.append(rod("cap", (x, y, levels[2] + .012 + h2), (x, y, levels[2] + .036 + h2), r * .8, DARK, segs=24, bevel=.003))
            reels(ps, .52, y, levels[2] + .011, 6)
            for k in range(3):           # leads, coiled
                c = (-.45 + .38 * k, y, levels[1] + .03)
                ps.append(cable("coil", [(c[0] + (.105 + .008 * math.sin(i * 1.7)) * math.cos(i * .7), c[1] + .105 * math.sin(i * .7), c[2] + .0016 * i) for i in range(28)], .009, (RUBBER, SPINES[0], RUBBER)[k], sides=2, steps=3))
            carton(ps, .56, y, levels[1] + .011, .26, .30, .30, 0)
            ps += [box("chest", (.62, .32, .24), (-.35, y, levels[0] + .135), SPINES[1], .012), box("chest_lid", (.63, .33, .02), (-.35, y, levels[0] + .262), DARK, .006)]
            ps += [box("hasp", (.04, .012, .06), (-.35 + s * .18, y - .166, levels[0] + .24), STEEL, .003) for s in (-1, 1)]
            carton(ps, .36, y, levels[0] + .012, .44, .32, .33, 5)
            carton(ps, .1, y, levels[4] + .011, .60, .36, .22, 3)
        finish(ps, name, 1024, .7, 5)

    rack("rack_a", 1)
    rack("rack_b", 2)

    # The bench. Wood on steel, instruments at the back, and what was being mended in front of them.
    rnd.seed(8)
    ps = [box("top", (2.1, .72, .05), (0, -.38, .895), WOOD, .008), box("back", (2.1, .03, .12), (0, -.035, .98), WOOD, .006)]
    for sx in (-1, 1):
        for y in (-.09, -.67):
            ps.append(box("leg", (.05, .05, .87), (sx * .98, y, .435), GREY, .004))
        ps.append(box("side", (.04, .56, .05), (sx * .98, -.38, .20), GREY, .004))
    ps.append(box("bar", (1.94, .04, .05), (0, -.09, .20), GREY, .004))
    ps.append(box("drawers", (.46, .60, .56), (.70, -.38, .585), GREY, .008))
    for k in range(3):
        z = .775 - .185 * k
        ps += [box("front", (.43, .014, .17), (.70, -.685 - (.09 if k == 1 else 0), z), GREY, .005), box("pull", (.12, .018, .018), (.70, -.70 - (.09 if k == 1 else 0), z + .03), STEEL, .004)]
    ps.append(box("tray", (.42, .10, .13), (.70, -.725, .585), DARK, .003))
    T = .92
    # A scope, a supply and a meter.
    ps += [box("scope", (.36, .34, .27), (-.62, -.24, T + .15), GREY, .014), box("face", (.33, .012, .24), (-.62, -.412, T + .15), DARK, .005), box("tube", (.17, .008, .135), (-.68, -.420, T + .175), SCOPE, .003)]
    for i in range(3):
        for j in range(2):
            c = Vector((-.545 + .042 * i, -.418, T + .225 - .06 * j))
            ps.append(rod("knob", c, c + Vector((0, -.022, 0)), .013, PANEL if j else STEEL, segs=16, bevel=.002))
    for i in range(4):
        c = Vector((-.75 + .055 * i, -.418, T + .062))
        ps.append(rod("knob", c, c + Vector((0, -.020, 0)), .016, STEEL, segs=16, bevel=.002))
    ps.append(rod("handle", (-.74, -.24, T + .305), (-.50, -.24, T + .305), .009, RUBBER, segs=10))
    for x in (-.73, -.51):
        ps.append(rod("mount", (x, -.24, T + .28), (x, -.24, T + .305), .008, RUBBER, segs=10))
    ps += [box("supply", (.30, .28, .16), (-.22, -.22, T + .085), SPINES[2], .010), box("supply_face", (.28, .010, .14), (-.22, -.364, T + .085), DARK, .004), box("dial", (.09, .006, .06), (-.285, -.371, T + .105), PAPER, .002), box("dial", (.09, .006, .06), (-.155, -.371, T + .105), PAPER, .002)]
    for i in range(4):
        c = Vector((-.32 + .066 * i, -.369, T + .04))
        ps.append(rod("post_", c, c + Vector((0, -.022, 0)), .009, (RED, RUBBER, RED, AMBER)[i], segs=12, bevel=.002))
    ps.append(cable("lead", [(-.32, -.39, T + .04), (-.33, -.46, T + .03), (-.22, -.52, T + .008), (-.05, -.50, T + .008), (.06, -.45, T + .03)], .004, RED))
    ps.append(cable("lead", [(-.254, -.39, T + .04), (-.25, -.44, T + .02), (-.12, -.47, T + .008), (.02, -.43, T + .008), (.10, -.42, T + .03)], .004, RUBBER))
    # A chassis with its lid off.
    ps += [box("chassis", (.34, .24, .045), (.17, -.40, T + .024), TIN, .004), box("board", (.29, .19, .004), (.17, -.40, T + .05), SPINES[1], 0)]
    for i in range(9):
        x, y = .05 + .1 * (i % 3) + rnd.uniform(-.02, .02), -.46 + .06 * (i // 3)
        ps.append(rod("part", (x, y, T + .05), (x, y, T + .05 + rnd.uniform(.02, .055)), rnd.uniform(.008, .016), (TIN, DARK, AMBER if i == 4 else SPINES[0])[i % 3], segs=14, bevel=.002))
    # An iron in its stand, a cup, a pile of notes.
    ps += [rod("stand", (.44, -.24, T), (.44, -.24, T + .02), .05, DARK, segs=20, bevel=.004), rod("spring", (.44, -.24, T + .02), (.50, -.24, T + .15), .016, STEEL, segs=14), rod("iron", (.48, -.24, T + .11), (.545, -.24, T + .25), .012, RED, segs=12, bevel=.003)]
    ps += [lathe("cup", [(0, 0), (.036, 0), (.040, .09), (.036, .09), (.033, .008), (0, .008)], PAPER, loc=(.86, -.52, T), segs=28), rod("dregs", (.86, -.52, T + .02), (.86, -.52, T + .022), .034, RUBBER, segs=24)]
    ps.append(lathe("ring", [(.034, 0), (.039, 0), (.039, .0006), (.034, .0006), (.034, 0)], DARK, loc=(.73, -.60, T), segs=32))
    sheets(ps, -.62, -.58, T, 5, .07, 8)
    sheets(ps, .72, -.36, T, 9, .02, -12)
    # Above it: a board with what mattered on it. Nothing on it can be read.
    B = 1.66
    ps += [box("pin", (1.35, .018, .80), (-.10, -.012, B), CARD, .004)] + [box("frame", (1.39, .028, .03), (-.10, -.014, B + s * .405), WOOD, .004) for s in (-1, 1)] + [box("frame", (.03, .028, .84), (-.10 + s * .68, -.014, B), WOOD, .004) for s in (-1, 1)]
    for i, (x, z, w, h, a) in enumerate(((-.60, 1.80, .21, .297, 2), (-.36, 1.83, .21, .297, -3), (-.56, 1.47, .297, .21, 1), (-.13, 1.72, .42, .297, 1), (.23, 1.86, .15, .10, -5), (.22, 1.66, .15, .21, 3), (.43, 1.80, .21, .297, -2), (.02, 1.43, .21, .15, 4), (.36, 1.42, .297, .21, -1))):
        R3 = Matrix.Rotation(math.radians(a), 3, "Y")
        c = Vector((x, -.024 - .0008 * (i % 2), z))
        at_ = lambda u, v, e=.001: c + R3 @ Vector((u, -e, v))
        ps.append(box("sheet", (w, .001, h), c, PAPER, 0, rot=R3))
        ps.append(ball("tack", at_(0, h / 2 - .015, .004), .006, (RED, TIP, TIN)[i % 3], (1, .7, 1)))
        if w == .42:             # rings and what joins them
            for k in range(3):
                q = Matrix.Rotation(math.pi / 2, 4, "X")
                ring = lathe("circle", [(.030 + .016 * k, 0), (.032 + .016 * k, 0), (.032 + .016 * k, .0006), (.030 + .016 * k, .0006), (.030 + .016 * k, 0)], INK, segs=36)
                ring.data.transform(Matrix.Translation(at_(-.09, 0, .0012)) @ q)
                ps.append(ring)
            for k in range(5):
                ps.append(box("line", (.13, .0006, .002), at_(.10, .09 - .04 * k), INK, 0, rot=R3))
            ps.append(box("line", (.10, .0006, .002), at_(-.02, .0), INK, 0, rot=R3))
        else:
            for k in range(int(h / .03) - 2):
                n = rnd.uniform(.45, .8) * w
                ps.append(box("line", (n, .0006, .0022), at_((n - .8 * w) / 2, h / 2 - .045 - .028 * k), INK, 0, rot=R3))
    finish(ps, "bench", 2048, .8, 5)

    # Two bays of instruments that watched the machine.
    rnd.seed(3)
    ps = []
    for b, x0 in enumerate((-.31, .31)):
        ps += [box("case", (.60, .56, 1.92), (x0, -.31, 1.0), DARK, .012), box("plinth", (.58, .52, .05), (x0, -.31, .025), RUBBER, .004)]
        for s in (-1, 1):
            ps.append(box("ear", (.03, .012, 1.80), (x0 + s * .268, -.594, 1.0), TRIM, .002))
        z, F = 1.88, -.597
        for h, kind in (((.17, "meters"), (.27, "reels"), (.13, "keys"), (.22, "blank"), (.17, "meters"), (.13, "lights"), (.30, "slats"), (.30, "blank")) if b == 0 else ((.13, "lights"), (.17, "keys"), (.30, "scope"), (.17, "meters"), (.13, "keys"), (.30, "slats"), (.22, "blank"), (.27, "blank"))):
            c = z - h / 2
            ps.append(box("unit", (.505, .02, h - .008), (x0, F, c), GREY if kind != "blank" else DARK, .003))
            for sx in (-1, 1):
                for sz in (-1, 1):
                    ps.append(rod("screw", (x0 + sx * .238, F - .008, c + sz * (h / 2 - .02)), (x0 + sx * .238, F - .013, c + sz * (h / 2 - .02)), .006, STEEL, segs=8))
            f = F - .011
            if kind == "meters":
                for k in range(3):
                    x = x0 - .15 + .15 * k
                    a = rnd.uniform(-.7, .3)
                    ps += [box("bezel", (.115, .014, .10), (x, f, c), RUBBER, .006), box("dial", (.095, .006, .08), (x, f - .008, c), PAPER, .002),
                           rod("needle", (x, f - .012, c - .025), (x + .05 * math.sin(a), f - .012, c - .025 + .05 * math.cos(a)), .0012, RED, segs=6)]
            elif kind == "reels":
                for s in (-1, 1):
                    x = x0 + s * .115
                    ps += [rod("reel", (x, f, c + .01), (x, f - .012, c + .01), .098, TIN, segs=36, bevel=.002), rod("tape", (x, f - .010, c + .01), (x, f - .018, c + .01), .07 if s < 0 else .05, RUBBER, segs=32), rod("hub", (x, f - .012, c + .01), (x, f - .026, c + .01), .020, PANEL, segs=6)]
                ps.append(box("head", (.09, .02, .04), (x0, f, c - .105), STEEL, .003))
            elif kind == "keys":
                for k in range(8):
                    for j in range(2):
                        ps.append(box("key", (.030, .012, .022), (x0 - .175 + .05 * k, f - .004, c + .022 - .044 * j), (PANEL, DARK, PANEL, RED)[rnd.randrange(4)], .003))
            elif kind == "lights":
                for k in range(10):
                    x = x0 - .18 + .04 * k
                    on = (k * 7 + b * 3) % 5 == 0
                    ps.append(rod("light", (x, f, c + .012), (x, f - .008, c + .012), .007, AMBER if on else DARK, segs=12, bevel=.002))
                    ps.append(box("switch", (.008, .016, .022), (x, f - .006, c - .024), STEEL, .002))
            elif kind == "slats":
                for k in range(int(h / .026) - 1):
                    ps.append(box("slat", (.40, .010, .010), (x0, f, c - h / 2 + .03 + .026 * k), DARK, .002))
            elif kind == "scope":
                ps += [box("bezel", (.27, .016, .22), (x0 - .08, f, c), RUBBER, .007), box("tube", (.22, .008, .17), (x0 - .08, f - .008, c), SCOPE, .003)]
                for k in range(4):
                    ps.append(rod("knob", (x0 + .14 + .055 * (k % 2), f, c + .045 - .08 * (k // 2)), (x0 + .14 + .055 * (k % 2), f - .022, c + .045 - .08 * (k // 2)), .017, STEEL, segs=18, bevel=.002))
            z -= h
    for k in range(4):
        ps.append(cable("loom", [(-.4 + .2 * k, -.25, 1.95), (-.4 + .2 * k, -.22, 2.15), (-.3 + .14 * k, -.10, 2.35), (-.28 + .13 * k, -.05, 2.7), (-.28 + .13 * k, -.045, 3.4)], .013 + .003 * (k % 2), RUBBER))
    finish(ps, "instruments", 2048, .7, 5)

    # Filing, with a drawer left out.
    rnd.seed(4)
    ps = []
    for b, x0 in enumerate((-.24, .24)):
        ps.append(box("case", (.47, .58, 1.32), (x0, -.31, .67), GREY if b else SPINES[1], .008))
        for k in range(4):
            z, o = 1.17 - .315 * k, .30 if (b, k) == (1, 1) else 0
            ps += [box("front", (.43, .018, .295), (x0, -.607 - o, z), GREY if b else SPINES[1], .005), box("pull", (.12, .024, .018), (x0, -.622 - o, z + .02), STEEL, .004), box("card", (.08, .004, .04), (x0, -.618 - o, z + .08), PAPER, 0)]
            if o:
                ps += [box("tray", (.40, .30, .20), (x0, -.452 - o, z - .035), DARK, .002)] + [box("folder", (.36, .004, .22), (x0 + rnd.uniform(-.01, .01), -.36 - o - .024 * i, z + .02 + rnd.uniform(-.012, .02)), CARD if i % 3 else PAPER, 0) for i in range(10)]
    carton(ps, -.2, -.30, 1.33, .40, .36, .27, 7)
    reels(ps, .28, -.36, 1.33, 5)
    finish(ps, "filing", 1024, .8, 5)

    # Bottles of gas, chained to the wall.
    ps = []
    for x, m in ((-.15, GREEN), (.15, TIN)):
        ps += [lathe("bottle", [(0, 0), (.115, 0), (.118, .02), (.118, 1.22), (.10, 1.33), (.045, 1.40), (.035, 1.45), (0, 1.45)], m, loc=(x, -.17, 0), segs=36, bevel=.004),
               rod("valve", (x, -.17, 1.44), (x, -.17, 1.53), .016, STEEL, segs=14, bevel=.003), rod("wheel", (x, -.17, 1.53), (x, -.17, 1.545), .034, RED if m is GREEN else DARK, segs=20, bevel=.003),
               rod("out", (x, -.17, 1.48), (x, -.25, 1.48), .012, STEEL, segs=12)]
    ps += [rod("gauge", (-.15, -.25, 1.48), (-.15, -.272, 1.48), .030, STEEL, segs=22, bevel=.002), rod("face", (-.15, -.272, 1.48), (-.15, -.274, 1.48), .026, PAPER, segs=22)]
    ps.append(cable("hose", [(-.15, -.22, 1.48), (-.02, -.33, 1.40), (.02, -.34, 1.0), (-.05, -.33, .4), (-.32, -.24, .03), (-.6, -.10, .02)], .009, SPINES[0]))
    for z in (.55, 1.12):
        ps += [box("rail", (.62, .03, .05), (0, -.02, z), STEEL, .004), cable("chain", [(-.29, -.03, z), (-.28, -.20, z - .01), (-.15, -.297, z - .02), (0, -.285, z - .035), (.15, -.297, z - .02), (.28, -.20, z - .01), (.29, -.03, z)], .006, STEEL)]
    finish(ps, "bottles", 1024, .9, 5)

    ps = [rod("seat", (0, 0, .60), (0, 0, .645), .165, RUBBER, segs=36, bevel=.014), rod("post", (0, 0, .10), (0, 0, .60), .022, STEEL, segs=18), rod("sleeve", (0, 0, .10), (0, 0, .36), .032, GREY, segs=18, bevel=.004)]
    for i in range(5):
        a = math.tau * i / 5 + .3
        c, s = math.cos(a), math.sin(a)
        ps += [rod("arm", (0, 0, .12), (.25 * c, .25 * s, .065), .014, GREY, segs=10), rod("wheel", (.25 * c - .012 * s, .25 * s + .012 * c, .032), (.25 * c + .012 * s, .25 * s - .012 * c, .032), .031, RUBBER, segs=18, bevel=.004), rod("stem", (.25 * c, .25 * s, .04), (.25 * c, .25 * s, .08), .007, STEEL, segs=8)]
    finish(ps, "stool", 512, .8, 6)

    # For the table by the recorder: a lamp left on, notes, a cup. Stands on the table's middle, its top at 0.
    rnd.seed(9)
    ps = [rod("foot", (.50, -.24, 0), (.50, -.24, .022), .085, DARK, segs=32, bevel=.006), rod("stem", (.50, -.24, .02), (.60, -.22, .34), .008, STEEL, segs=10), ball("joint", (.60, -.22, .34), .014, STEEL), rod("arm", (.60, -.22, .34), (.30, -.12, .52), .007, STEEL, segs=10), ball("joint", (.30, -.12, .52), .013, STEEL)]
    shade = lathe("shade", [(.022, .02), (.030, .03), (.092, -.085), (.088, -.087), (.024, .018), (.022, .02)], SPINES[1], segs=36)
    bulb = ball("bulb", (0, 0, -.045), .026, WARM)
    for q in (shade, bulb):
        q.data.transform(Matrix.Translation((.28, -.115, .505)) @ Matrix.Rotation(.45, 4, "Y") @ (Matrix() if q is shade else Matrix.Translation(q.location)))
        q.location = (0, 0, 0)
        ps.append(q)
    sheets(ps, .22, .10, 0, 6, .05, 14)
    sheets(ps, -.62, .16, 0, 3, .07, -20)
    ps += [rod("pencil", (.10, .22, .010), (.25, .16, .010), .0036, SPINES[3], segs=6)]
    ps += [lathe("cup", [(0, 0), (.036, 0), (.040, .09), (.036, .09), (.033, .008), (0, .008)], PANEL, loc=(.64, .14, 0), segs=28), rod("dregs", (.64, .14, .012), (.64, .14, .014), .034, RUBBER, segs=24)]
    reels(ps, -.70, -.20, 0, 4, .08)
    finish(ps, "tabletop", 1024, .6, 6)
    if not os.environ.get("BAKE_ONLY"):
        keep("lab_work", out)


globals()[part]()
