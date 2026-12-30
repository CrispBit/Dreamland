"""The training robots from the storyboard: a dome that is flat underneath, angry eyes, a leafy sprout
on top, thin curved legs and big pointed feet. No arms: *stab* *stab* is done with the feet.

blender -b --python art/robot.py -- robot|flyer
The flyer is the same machine on much larger leaves, which spin and carry it.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
from common import _finish

name = sys.argv[sys.argv.index("--") + 1]
FLYER = name == "flyer"
reset()
PAINT = material("robot_paint", "#7a806d" if not FLYER else "#64798f", 0.44, 0.0)
TRIM = material("robot_trim", "#3b4138" if not FLYER else "#2d3a4a", 0.5, 0.0)
DARK = material("robot_frame", "#23262a", 0.45, 0.8)
STEEL = material("robot_steel", "#b4b9be", 0.24, 1.0)
GAP = material("robot_rubber", "#0d0e10", 0.9)
LEAF = material("robot_leaf", "#56802f", 0.55, 0.0)
VEIN = material("robot_vein", "#a5bd6a", 0.5, 0.0)
EYE = material("robot_eye", "#ff5a1f", 0.3, emit=11)
CORE = material("energy", "#4f9dff", 0.3, emit=7)
for m in (LEAF, VEIN, GAP):
    m["wear"], m["grime"] = 0.0, 0.35

TOP, RIM = 1.66, 1.00
bones = {
    "root": (None, (0, 0, 0), (0, .15, 0)),
    "pelvis": ("root", (0, 0, .96), (0, 0, 1.04)),
    "body": ("pelvis", (0, 0, 1.04), (0, 0, 1.60)),
    "rotor": ("body", (0, 0, TOP), (0, 0, TOP + .14)),
}
parts = []
P = parts.append

# --- the dome, flat underneath --------------------------------------------------

dome = [(0, TOP), (.11, TOP - .008), (.22, TOP - .040), (.315, TOP - .105), (.385, TOP - .20), (.425, TOP - .32),
        (.440, TOP - .45), (.442, TOP - .60)]
curve = smooth_profile(dome, 10)
P(lathe("shell", curve, PAINT, scale=(1, .94), bone="body", angle=60, segs=96))


def radius(z):
    for (r0, z0), (r1, z1) in zip(curve, curve[1:]):
        if z1 <= z <= z0:
            return r0 + (r1 - r0) * (z0 - z) / max(z0 - z1, 1e-9)
    return .442


def surface(deg, z):
    """A point on the shell. deg is measured from the front, positive to the robot's right."""
    a = math.radians(90 - deg)
    return Vector((radius(z) * math.cos(a), .94 * radius(z) * math.sin(a), z))


def on_dome(deg, z, lift):
    """A frame on the shell: X along it, Y up it, Z out of it."""
    p = surface(deg, z)
    x = (surface(deg - 1.2, z) - surface(deg + 1.2, z)).normalized()
    y = (surface(deg, z + .02) - p).normalized()
    n = x.cross(y).normalized()
    return Matrix.Translation(p + n * lift) @ Matrix((x, n.cross(x), n)).transposed().to_4x4()


def armour(d0, d1, z0, z1, mat, lift=.010, sink=.010, cut=.0, bevel=.004):
    """A curved plate lying on the shell between two headings and two heights. cut takes the corners off."""
    n, k = max(3, int(abs(d1 - d0) / 5)), max(3, int(abs(z1 - z0) / .03))
    bm = bmesh.new()
    grid = {}
    for i in range(n + 1):
        for j in range(k + 1):
            d, z = d0 + (d1 - d0) * i / n, z0 + (z1 - z0) * j / k
            if cut:      # narrow the top
                mid = (d0 + d1) / 2
                d = mid + (d - mid) * (1 - cut * j / k)
            m = on_dome(d, z, 0)
            c, nrm = m.translation, m.col[2].to_3d()
            grid[i, j] = (bm.verts.new(c + nrm * lift), bm.verts.new(c - nrm * sink))
    for i in range(n):
        for j in range(k):
            q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
            bm.faces.new([grid[a][0] for a in q])
            bm.faces.new([grid[a][1] for a in reversed(q)])
    rim = [(i, 0) for i in range(n)] + [(n, j) for j in range(k)] + [(i, k) for i in range(n, 0, -1)] + [(0, j) for j in range(k, 0, -1)]
    for a, b in zip(rim, rim[1:] + rim[:1]):
        bm.faces.new((grid[a][1], grid[b][1], grid[b][0], grid[a][0]))
    P(_finish(bm, "armour", mat, bevel, bone="body", angle=40))


def bolt(deg, z, lift=.010, r=.009, mat=STEEL):
    m = on_dome(deg, z, lift)
    n = m.col[2].to_3d()
    c = m.translation
    P(rod("washer", c - n * .004, c + n * .002, r * 1.55, DARK, segs=14, bone="body"))
    P(rod("bolt", c, c + n * .007, r, mat, r2=r * .8, segs=6, bone="body"))


def groove(points, r=.0045):
    """A panel gap: a dark line sunk into the paint."""
    P(cable("gap", [on_dome(d, z, -.0012).translation for d, z in points], r, GAP, bone="body", sides=1, steps=2))


# A heavy skirt of separate plates around the bottom, darker than the dome.
for i in range(8):
    c = i * 45 + 22.5
    armour(c - 21, c + 21, RIM + .062, RIM + .175, TRIM, .013, cut=.06)
    for d in (-17, 17):
        bolt(c + d, RIM + .118, .013)
# The collar that closes it, with a machined step.
P(lathe("rim", smooth_profile([(.436, RIM + .066), (.462, RIM + .060), (.468, RIM + .046)], 3) +
        [(.468, RIM + .020), (.458, RIM + .012), (.458, RIM + .000), (.436, RIM - .012), (0, RIM - .012)],
        DARK, scale=(1, .94), bone="body", angle=40, segs=96))
for i in range(24):
    a = math.radians(i * 15 + 7.5)
    d = Vector((math.cos(a), math.sin(a) * .94, 0))
    P(rod("stud", d * .464 + Vector((0, 0, RIM + .033)), d * .474 + Vector((0, 0, RIM + .033)), .0085, STEEL, segs=8, bone="body"))
# Underneath: the glowing port, set in a ring of fins.
P(lathe("port", [(.125, RIM - .010), (.185, RIM - .010), (.185, RIM - .027), (.125, RIM - .027), (.125, RIM - .010)],
        CORE, bone="body", segs=48))
P(lathe("portring", [(.196, RIM - .012), (.225, RIM - .012), (.218, RIM - .036), (.200, RIM - .036), (.196, RIM - .012)],
        STEEL, bone="body", segs=48))
for i in range(20):
    a = math.radians(i * 18)
    d = Vector((math.cos(a), math.sin(a) * .94, 0))
    P(box("fin", (.15, .010, .020), d * .325 + Vector((0, 0, RIM - .016)), DARK, .003, Matrix.Rotation(a, 4, "Z"), bone="body"))

# Panel gaps on the dome itself: a cap line, then spokes that stop short of the face.
CAP = TOP - .075
groove([(d, CAP) for d in range(0, 361, 10)])
for d in (58, -58, 118, -118, 180):
    groove([(d, CAP - (CAP - RIM - .18) * k / 9) for k in range(10)])
for d in (0, 58, 118, 180, -118, -58):
    bolt(d, TOP - .058, 0, .008)
for d in (58, -58, 118, -118):
    for z in (1.50, 1.38, 1.26):
        bolt(d + (4.2 if d > 0 else -4.2), z, 0, .0065)
# Rivets along the cap line, a second line low round the back, and small covers let into the panels.
for i in range(36):
    d = i * 10 + 5
    m = on_dome(d, CAP - .017, 0)
    c, n = m.translation, m.col[2].to_3d()
    P(rod("rivet", c - n * .002, c + n * .0028, .0050, PAINT, r2=.0032, segs=10, bone="body"))
groove([(d, 1.212) for d in range(60, 301, 8)], .0036)
for s in (-1, 1):
    armour(s * 132, s * 152, 1.29, 1.40, PAINT, .007, cut=.0, bevel=.003)
    for d, z in ((134.5, 1.303), (149.5, 1.303), (134.5, 1.387), (149.5, 1.387)):
        bolt(s * d, z, .007, .0052)
    m = on_dome(s * 142, 1.345, .007)
    P(box("latch", (.034, .014, .010), (0, 0, 0), STEEL, .003, m, bone="body"))
    # Gills under the shoulder, and a grab rail above.
    for i in range(4):
        m = on_dome(s * (69 + i * 3.4), 1.262, .001)
        P(box("gill", (.011, .060, .006), (0, 0, 0), GAP, .002, m, bone="body"))
        P(box("gillfin", (.004, .062, .012), (0, 0, 0), TRIM, .0015, m @ Matrix.Translation((-s * .007, 0, .003)), bone="body"))
    a, b = on_dome(s * 72, 1.478, 0), on_dome(s * 104, 1.478, 0)
    mid = [on_dome(s * (72 + 32 * t), 1.478, .034).translation for t in (.14, .5, .86)]
    P(cable("rail", [a.translation] + mid + [b.translation], .0068, STEEL, bone="body", sides=2, steps=5))
    for e in (a, b):
        n = e.col[2].to_3d()
        P(rod("railfoot", e.translation - n * .003, e.translation + n * .006, .015, DARK, segs=16, bevel=.0015, bone="body"))
# A breather under the eyes.
for i in range(3):
    m = on_dome(0, 1.222 + i * .017, .001)
    P(box("breather", (.070 - i * .012, .0065, .006), (0, 0, 0), GAP, .002, m, bone="body"))

# Round access caps on the sides.
for s in (-1, 1):
    m = on_dome(s * 88, 1.345, 0)
    c, n = m.translation, m.col[2].to_3d()
    P(rod("cap", c - n * .02, c + n * .016, .078, TRIM, bevel=.006, segs=36, bone="body"))
    P(rod("cap2", c, c + n * .022, .054, DARK, bevel=.004, segs=36, bone="body"))
    P(rod("cap3", c, c + n * .030, .030, STEEL, bevel=.005, segs=6, bone="body"))
    for i in range(6):
        a = math.radians(i * 60)
        q = m @ Vector((math.cos(a) * .066, math.sin(a) * .066, .014))
        P(rod("capbolt", q, q + n * .007, .0055, STEEL, segs=6, bone="body"))
# A service hatch with cooling slots on the back.
armour(158, 202, 1.23, 1.47, TRIM, .012, cut=.10)
for i in range(5):
    m = on_dome(180, 1.285 + i * .032, .012)
    P(box("slot", (.17, .014, .016), (0, 0, 0), GAP, .004, m, bone="body"))
    m = m @ Matrix.Translation((0, .010, .004)) @ Matrix.Rotation(math.radians(25), 4, "X")
    P(box("louvre", (.18, .008, .018), (0, 0, 0), STEEL, .002, m, bone="body"))
for d, z in ((162, 1.25), (198, 1.25), (163.5, 1.45), (196.5, 1.45)):
    bolt(d, z, .012)

# --- the eyes: glowing lenses sunk behind a steel frame, under a heavy slanted lid --------------


def inset(pts, by):
    """Move a closed outline inwards, each point along the bisector of its corner."""
    out, n = [], len(pts)
    area = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1]))
    k = 1 if area > 0 else -1
    for i in range(n):
        a, p, b = Vector(pts[i - 1]), Vector(pts[i]), Vector(pts[(i + 1) % n])
        u, w = (p - a).normalized(), (b - p).normalized()
        d = Vector((-(u.y + w.y), u.x + w.x)) * k
        d = d.normalized() / max(.6, math.sqrt(max(0, (1 + u.dot(w)) / 2)))
        out.append((p.x + d.x * by, p.y + d.y * by))
    return out


def rounded(pts, k=.24, times=3):
    """Cut every corner again and again: outlines become true curves."""
    for t in range(times):
        out, c = [], k if t == 0 else .25
        for i, p in enumerate(pts):
            a, b, p = Vector(pts[i - 1]), Vector(pts[(i + 1) % len(pts)]), Vector(p)
            out += [tuple(p.lerp(a, c)), tuple(p.lerp(b, c))]
        pts = out
    return pts


def turned(layers, mat, m, name="slab", caps=True, angle=50):
    """Skin a stack of (outline, z) layers. All outlines have the same number of points."""
    bm = bmesh.new()
    lay = [[bm.verts.new((x, y, z)) for x, y in pts] for pts, z in layers]
    n = len(lay[0])
    for a, b in zip(lay, lay[1:] if caps else lay[1:] + lay[:1]):
        for i in range(n):
            bm.faces.new((a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]))
    if caps:
        bm.faces.new(lay[0]), bm.faces.new(lay[-1])
    bm.transform(m)
    P(_finish(bm, name, mat, 0, bone="body", angle=angle))


def slab(pts, z0, z1, r, mat, m, crown=0.0):
    """A plate with a properly rounded upper edge. crown raises its middle a little."""
    lay = [(pts, z0), (pts, z1 - r)]
    for i in range(1, 5):
        a = math.pi / 2 * i / 4
        lay.append((inset(pts, r * (1 - math.cos(a))), z1 - r + r * math.sin(a)))
    if crown:
        top = lay[-1][0]
        c = (sum(p[0] for p in top) / len(top), sum(p[1] for p in top) / len(top))
        for k in (.75, .5, .25):
            lay.append(([(c[0] + (x - c[0]) * k, c[1] + (y - c[1]) * k) for x, y in top], z1 + crown * (1 - k * k)))
    turned(lay, mat, m)


for s in (-1, 1):
    m = on_dome(s * 21, 1.345, .002)
    frame = [(-.106, .086), (.102, .020), (.096, -.062), (.036, -.094), (-.060, -.086), (-.104, -.038)]
    socket = [(-.086, .066), (.084, .010), (.078, -.050), (.030, -.076), (-.050, -.068), (-.084, -.030)]
    lens = [(-.072, .052), (.070, .004), (.064, -.040), (.026, -.062), (-.042, -.056), (-.070, -.022)]
    lid = [(-.130, .130), (.128, .046), (.114, -.004), (-.020, .038), (-.126, .066)]
    # The outline is drawn with its inner corner on the +X side, which is the viewer's right.
    inner = -1 if s < 0 else 1
    o = lambda pts, k=.24: [(x * inner, y) for x, y in rounded(pts, k)][::inner]
    f, g = o(frame), o(socket)
    # The frame: a bevelled ring that slopes down to the lens, with a thin steel lip inside it.
    turned([(f, -.02), (f, .024), (inset(f, .0012), .0285), (inset(f, .0040), .0315), (inset(f, .0075), .0325), (inset(g, -.0050), .0300),
            (inset(g, -.0015), .0270), (g, .0220), (g, -.02)], DARK, m, "frame", caps=False)
    turned([(inset(g, -.001), .010), (inset(g, -.001), .0175), (inset(g, .0025), .0190), (inset(g, .0050), .0175), (inset(g, .0050), .010)], STEEL, m, "lip", caps=False)
    P(plate("socket", g, .020, GAP, m, 0, bone="body"))
    slab(o(lens), 0, .0175, .004, EYE, m, crown=.004)
    brow = o(lid, .17)
    slab(brow, -.028, .048, .008, TRIM, m)
    slab(inset(brow, .013), .046, .0515, .0025, TRIM, m)          # a plate let into the lid
    for x, y in ((-.098, .094), (.090, .028)):
        c = m @ Vector((x * inner, y, .0505))
        n = m.col[2].to_3d()
        P(rod("lidbolt", c, c + n * .007, .0075, STEEL, segs=6, bone="body"))

# --- the leaves ----------------------------------------------------------------


def leaf(length, width, rise, droop, heading, pitch=0.0, start=0.0, blade=False):
    """A pointed leaf that arches up from the stem and falls off toward the tip.

    A blade is flatter, pitched like a propeller and edged with steel.
    """
    bm = bmesh.new()
    n, k = 36, 12
    base = Matrix.Translation((0, 0, TOP + .115)) @ Matrix.Rotation(math.radians(heading), 4, "Z")
    top = lambda t: rise * math.sin(t * math.pi * .55) - droop * t * t

    def half(t):
        if not 0 < t < 1:
            return .002
        if blade:       # narrow root, widest two thirds out, swept to a point
            return width * min(1, .30 + 1.35 * t) * min(1, ((1 - t) / .30)) ** .62 + .002
        return width * math.sin(math.pi * min(t * 1.02, 1) ** .72) ** .8 + .006 * (1 - t)

    def at(t, u, lift=0.0):
        w = half(t)
        tw = pitch * (1 - .45 * t)
        fold = (.07 if blade else .32) * w * abs(u) ** 1.4
        ripple = (0 if blade else .010) * math.sin(t * 17) * abs(u) ** 2 * w / width
        sweep = .07 * t * t if blade else 0
        return Vector((u * w * math.cos(tw) + sweep, start + (length - start) * t, top(t) + fold + ripple + u * w * math.sin(tw) + lift))
    # Where each point is on the leaf, for the veins in surface_detail(): metres across, metres along, 0..1 to the edge.
    lay = bm.verts.layers.float_vector.new("leaf")
    rows = []
    for i in range(n + 1):
        rows.append([bm.verts.new(at(i / n, j / k * 2 - 1)) for j in range(k + 1)])
        for j, v in enumerate(rows[-1]):
            u = j / k * 2 - 1
            v[lay] = Vector((u * half(i / n), (length - start) * i / n, u))
    for a, b in zip(rows, rows[1:]):
        for j in range(k):
            bm.faces.new((a[j], a[j + 1], b[j + 1], b[j]))
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bm.transform(base)
    ob = _finish(bm, "leaf", LEAF, 0, bone="rotor", angle=70)
    mod = ob.modifiers.new("thick", "SOLIDIFY")
    mod.thickness, mod.offset = .009 if blade else .0032, 0
    apply_modifiers(ob)
    P(ob)
    P(cable("midrib", [base @ at(t, 0, .004) for t in (0, .2, .4, .6, .8, .97)], .0068 if blade else .0036, VEIN, bone="rotor", sides=2, steps=4))
    veins = 8 if blade else 0          # a leaf's own are baked, see surface_detail()
    for i in range(1, veins + 1):
        t = i / (veins + 1.6)
        for u in (-1, 1):
            P(cable("vein", [base @ at(min(t + q * .10, 1), u * q * .86, .0045) for q in (.05, .4, .7, 1)], .0030, VEIN, bone="rotor", sides=1, steps=2))
    if blade:
        # Steel on the leading edge and the tip.
        P(cable("edge", [base @ at(t, 1) for t in (.10, .25, .4, .55, .7, .85, .95, .995)], .0085, STEEL, bone="rotor", sides=1, steps=4))
        a, b = base @ at(.10, 0), base @ Vector((0, .02, 0))
        P(rod("grip", b, a, .026, DARK, r2=.018, segs=14, bevel=.003, bone="rotor"))


P(lathe("collar", [(.100, TOP - .014), (.098, TOP + .008), (.074, TOP + .016), (.060, TOP + .030), (.036, TOP + .034), (0, TOP + .034)],
        DARK, bone="body", segs=40))
for i in range(6):
    a = math.radians(i * 60 + 30)
    q = Vector((math.cos(a) * .086, math.sin(a) * .086, TOP + .008))
    P(rod("collarbolt", q, q + Vector((0, 0, .010)), .0065, STEEL, segs=6, bone="body"))
if FLYER:
    # A real rotor head: mast, hub, and four long blades grown as leaves.
    P(rod("mast", (0, 0, TOP), (0, 0, TOP + .10), .020, STEEL, segs=20, bone="rotor"))
    P(lathe("hub", smooth_profile([(0, TOP + .165), (.030, TOP + .158), (.052, TOP + .135), (.056, TOP + .110), (.044, TOP + .088), (0, TOP + .084)], 4),
            DARK, bone="rotor", segs=32))
    P(ball("bud", (0, 0, TOP + .176), .020, LEAF, (1, 1, 1.4), bone="rotor"))
    P(rod("crown", (0, 0, TOP + .150), (0, 0, TOP + .166), .024, STEEL, segs=6, bevel=.002, bone="rotor"))
    # The swashplate: a still ring below, a turning one above, and rods from it that pitch the blades.
    for z0, z1, r, mat, b in ((.040, .050, .066, DARK, "body"), (.052, .064, .062, STEEL, "rotor")):
        P(lathe("swash", [(.024, TOP + z0), (r - .002, TOP + z0), (r, TOP + z0 + .002), (r, TOP + z1 - .002), (r - .002, TOP + z1), (.024, TOP + z1), (.024, TOP + z0)],
                mat, bone=b, segs=40))
    for i in range(3):
        a = math.radians(i * 120 + 60)
        d = Vector((math.cos(a), math.sin(a), 0))
        P(rod("actuator", d * .056 + Vector((0, 0, TOP + .012)), d * .056 + Vector((0, 0, TOP + .044)), .0065, STEEL, segs=12, bone="body"))
        P(rod("actuatorboot", d * .056 + Vector((0, 0, TOP + .010)), d * .056 + Vector((0, 0, TOP + .028)), .0105, DARK, segs=14, bevel=.002, bone="body"))
    for i in range(4):
        R = Matrix.Rotation(math.radians(i * 90), 4, "Z")
        at = lambda x, y, z: R @ Vector((x, y, TOP + z))
        # The arm that carries the blade: two cheeks, a cross bolt and a pitch horn with its rod.
        for z in (.098, .132):
            P(box("yoke", (.044, .074, .007), (0, .080, TOP + z), STEEL, .002, None, bone="rotor"))
            parts[-1].data.transform(R)
        for y in (.068, .098):
            P(rod("yokebolt", at(0, y, .090), at(0, y, .140), .0072, DARK, segs=6, bevel=.001, bone="rotor"))
        P(rod("horn", at(.012, .090, .110), at(.052, .078, .106), .0068, DARK, r2=.0055, segs=12, bone="rotor"))
        P(ball("hornball", at(.053, .077, .105), .0092, STEEL, bone="rotor"))
        P(rod("pitchrod", at(.053, .077, .105), at(.044, .034, .060), .0046, STEEL, segs=10, bone="rotor"))
        P(ball("rodend", at(.044, .034, .061), .0085, DARK, bone="rotor"))
    for h in (0, 90, 180, 270):
        leaf(.92, .098, .085, .035, h, .24, .05, blade=True)
else:
    P(cable("stem", [(0, 0, TOP), (.008, 0, TOP + .05), (0, 0, TOP + .12)], .015, LEAF, bone="rotor"))
    P(ball("bud", (0, 0, TOP + .120), .024, LEAF, (1, 1, .9), bone="rotor"))
    leaf(.37, .098, .17, .13, 82)
    leaf(.37, .098, .17, .13, -98)
    leaf(.21, .056, .16, .04, -20)

# --- legs ----------------------------------------------------------------------

P(rod("waist", (0, 0, .950), (0, 0, 1.0), .105, DARK, bevel=.01, segs=32, bone="pelvis"))
P(rod("axle", (-.25, 0, .955), (.25, 0, .955), .030, DARK, bone="pelvis"))
for x in (-.13, .13):
    P(rod("bearing", (x - .02, 0, .955), (x + .02, 0, .955), .044, STEEL, bevel=.004, segs=24, bone="pelvis"))


def hinge(c, r, w, bone_, mat=STEEL):
    """A pin across the joint with a cap on each end."""
    x = Vector((1, 0, 0))
    P(rod("drum", c - x * w * .72, c + x * w * .72, r, DARK, bevel=.004, segs=28, bone=bone_))
    for q in (-1, 1):
        P(rod("cheek", c + x * q * w * .60, c + x * q * w, r * 1.12, mat, bevel=.005, segs=28, bone=bone_))
        P(rod("nut", c + x * q * w, c + x * q * (w + .010), r * .42, DARK, bevel=.002, segs=6, bone=bone_))


def limb(a, b, bow, r0, r1, bone_):
    """A curved strut that tapers, a painted guard over its front, and a ram behind it."""
    pts = [a.lerp(b, t) + bow * math.sin(t * math.pi) for t in [i / 14 for i in range(15)]]
    bm = bmesh.new()
    rings, guard = [], []
    for i, p in enumerate(pts):
        t = i / 14
        d = (pts[min(i + 1, 14)] - pts[max(i - 1, 0)]).normalized()
        x = d.cross(Vector((0, 1, 0))).normalized()
        y = x.cross(d).normalized()           # forward
        r = r0 + (r1 - r0) * t
        rings.append([bm.verts.new(p + (x * math.cos(q) + y * math.sin(q)) * r) for q in [math.tau * k / 16 for k in range(16)]])
        guard.append((p, x, y, r))
    for A, B in zip(rings, rings[1:]):
        for k in range(16):
            bm.faces.new((A[k], A[(k + 1) % 16], B[(k + 1) % 16], B[k]))
    bm.faces.new(rings[0]), bm.faces.new(rings[-1])
    P(_finish(bm, "strut", DARK, bone=bone_, angle=60))
    # The guard wraps the front two thirds, swelling in the middle.
    bm = bmesh.new()
    K, span = 14, math.radians(72)
    rows = []
    use = guard[2:13]
    for i, (p, x, y, r) in enumerate(use):
        swell = r * 1.22 + .013 * math.sin(math.pi * (i + .7) / (len(use) + .4))
        # Seat both ends on the strut, leaving clearance under the arch.
        inner = r if i in (0, len(use) - 1) else swell
        row = []
        for k in range(K + 1):
            q = math.pi / 2 + (k / K * 2 - 1) * span
            radial = x * math.cos(q) + y * math.sin(q)
            row.append((bm.verts.new(p + radial * (swell + .007)), bm.verts.new(p + radial * inner * .9)))
        rows.append(row)
    n = len(rows)
    for i in range(n - 1):
        for k in range(K):
            q = [(i, k), (i, k + 1), (i + 1, k + 1), (i + 1, k)]
            bm.faces.new([rows[u][w][0] for u, w in q])
            bm.faces.new([rows[u][w][1] for u, w in reversed(q)])
    rim = [(0, k) for k in range(K)] + [(i, K) for i in range(n - 1)] + [(n - 1, k) for k in range(K, 0, -1)] + [(i, 0) for i in range(n - 1, 0, -1)]
    for u, w in zip(rim, rim[1:] + rim[:1]):
        bm.faces.new((rows[u[0]][u[1]][0], rows[u[0]][u[1]][1], rows[w[0]][w[1]][1], rows[w[0]][w[1]][0]))
    P(_finish(bm, "guard", PAINT, .003, bone=bone_, angle=40))
    for i in (1, 13):
        p, x, y, r = guard[i]
        d = x.cross(y).normalized()
        P(rod("band", p - d * .009, p + d * .009, r * 1.34, STEEL, bevel=.003, segs=20, bone=bone_))
    # Rams on both sides of the strut, clear of the guard: a sleeve with a gland, a bright rod, an eye at each end.
    side = lambda i, q, k: guard[i][0] + guard[i][1] * q * (guard[i][3] + k) - guard[i][2] * .010
    for q in (-1, 1):
        s0, s1, s2 = side(2, q, .024), side(7, q, .032), side(12, q, .024)
        d = (s1 - s0).normalized()
        P(rod("sleeve", s0, s1, .0135, TRIM, bevel=.002, segs=18, bone=bone_))
        P(rod("gland", s1 - d * .012, s1 + d * .006, .0162, STEEL, bevel=.002, segs=18, bone=bone_))
        P(rod("port", s0 + d * .026, s0 + d * .036, .0158, DARK, bevel=.0015, segs=18, bone=bone_))
        P(rod("ram", s1, s2, .0078, STEEL, segs=14, bone=bone_))
        for i, e in ((2, s0), (12, s2)):
            x = guard[i][1]
            P(rod("lug", guard[i][0], e + x * q * .013, .0090, DARK, segs=12, bevel=.0015, bone=bone_))
            P(ball("eye", e, .0145, STEEL, bone=bone_))
    # A hose down the back of it.
    back = lambda i, k: guard[i][0] - guard[i][2] * (guard[i][3] + k)
    P(cable("hose", [back(2, .002), back(5, .020), back(9, .020), back(12, .002)], .0068, GAP, bone=bone_, sides=2, steps=5))


def foot(x, F):
    """A pointed shoe: armour over a dark sole, ending in the steel point it stabs with."""
    # Stations from heel to tip: y, half width, height of the top, height of the shoulder.
    st = [(-.175, .058, .062, .046), (-.150, .082, .090, .056), (-.09, .104, .118, .064), (-.02, .116, .122, .068), (.06, .115, .108, .064),
          (.14, .100, .088, .056), (.22, .078, .070, .048), (.30, .056, .056, .042), (.37, .036, .046, .037)]
    bm = bmesh.new()
    rings = []
    for y, w, top, sh in st:
        ring = [(-w, .034), (-w * 1.0, sh), (-w * .72, sh + (top - sh) * .62), (-w * .24, top), (w * .24, top), (w * .72, sh + (top - sh) * .62), (w, sh), (w, .034)]
        rings.append([bm.verts.new((x + a, y, z)) for a, z in ring])
    for A, B in zip(rings, rings[1:]):
        for k in range(8):
            bm.faces.new((A[k], A[(k + 1) % 8], B[(k + 1) % 8], B[k]))
    bm.faces.new(rings[0]), bm.faces.new(rings[-1])
    P(_finish(bm, "shoe", PAINT, .010, 3, bone=F, angle=20))
    sole = [(a, b) for b, a, *_ in st]
    outline = [(w * 1.05 + .004, y - (.008 if i == 0 else 0)) for i, (w, y) in enumerate(sole)]
    outline = outline + [(-w, y) for w, y in reversed(outline)]
    P(plate("sole", outline, .036, DARK, Matrix.Translation((x, 0, .018)), .006, bone=F))
    # Overlapping toe plates and a heel cup.
    for y0, y1, lift in ((.055, .135, .010), (.150, .220, .009), (.235, .300, .008)):
        bm = bmesh.new()
        lay = []
        for y in (y0, y1):
            i = next(i for i in range(len(st) - 1) if st[i][0] <= y <= st[i + 1][0])
            t = (y - st[i][0]) / (st[i + 1][0] - st[i][0])
            w, top, sh = [st[i][q] + (st[i + 1][q] - st[i][q]) * t for q in (1, 2, 3)]
            for g in (lift, -.004):
                lay.append([bm.verts.new((x + a, y, z)) for a, z in
                            [(-w - g, sh - .010), (-w - g * .8, sh + g * .4), (-w * .72, sh + (top - sh) * .62 + g), (-w * .24, top + g), (w * .24, top + g),
                             (w * .72, sh + (top - sh) * .62 + g), (w + g * .8, sh + g * .4), (w + g, sh - .010)]])
        a, ai, b, bi = lay
        for u, v in ((a, b), (b, bi), (bi, ai), (ai, a)):
            for k in range(7):
                bm.faces.new((u[k], u[k + 1], v[k + 1], v[k]))
        for k in (0, 7):
            bm.faces.new((a[k], b[k], bi[k], ai[k]))
        P(_finish(bm, "toeplate", TRIM, .003, bone=F, angle=28))
    for q in (-1, 1):
        for y, z, w in ((-.10, .052, .1035), (-.02, .052, .1165)):
            P(rod("shoebolt", (x + q * (w - .004), y, z), (x + q * (w + .007), y, z), .008, STEEL, segs=6, bone=F))
    P(box("heel", (.074, .040, .054), (x, -.182, .048), TRIM, .007, bone=F))
    # The point: a four-sided blade with a dark socket.
    P(rod("socket", (x, .335, .037), (x, .398, .037), .034, DARK, r2=.025, segs=20, bevel=.003, bone=F))
    bm = bmesh.new()
    prof = [(.38, .026, .022), (.42, .031, .022), (.50, .015, .011), (.57, .0015, .0015)]
    rings = [[bm.verts.new(v) for v in ((x - w, y, .037), (x, y, .037 + h), (x + w, y, .037), (x, y, .037 - h))] for y, w, h in prof]
    for A, B in zip(rings, rings[1:]):
        for k in range(4):
            bm.faces.new((A[k], A[(k + 1) % 4], B[(k + 1) % 4], B[k]))
    bm.faces.new(rings[0]), bm.faces.new(rings[-1])
    P(_finish(bm, "blade", STEEL, .0007, bone=F, angle=20))


for s, side in ((-1, "l"), (1, "r")):   # facing +Y, left is -X
    hip, knee = Vector((s * .22, 0, .95)), Vector((s * .285, .13, .55))
    ank, toe = Vector((s * .27, -.05, .13)), Vector((s * .27, .30, .04))
    T, S, F = f"thigh_{side}", f"calf_{side}", f"foot_{side}"
    bones[T], bones[S], bones[F] = ("pelvis", hip, knee), (T, knee, ank), (S, ank, toe)
    P(ball("hipj", hip, .058, STEEL, bone=T))
    P(rod("hipcap", hip + Vector((s * .040, 0, 0)), hip + Vector((s * .066, 0, 0)), .040, TRIM, bevel=.005, segs=28, bone=T))
    limb(hip, knee, Vector((s * .035, .038, 0)), .032, .027, T)
    hinge(knee, .043, .046, S)
    P(ball("kneecap", knee + Vector((0, .030, .004)), .040, PAINT, (.95, .7, 1.25), bone=S))
    limb(knee, ank, Vector((s * .014, .046, 0)), .028, .023, S)
    hinge(ank, .036, .044, F)
    x = s * .27
    P(rod("anklepost", (x, -.05, .085), ank, .040, DARK, r2=.030, segs=20, bone=F))
    foot(x, F)

# --- surface -------------------------------------------------------------------


def surface_detail(m, n):
    """Cast metal is never quite smooth; leaves have a grain across the midrib."""
    if m in (GAP,):
        return None
    if m is LEAF:
        # Side veins leave the midrib at a slant, and a fine net fills the cells between them. The flesh there is
        # thin, so it is drawn lighter and yellower, as if light came through; it stays deep green along the veins.
        M = n.math
        a, xyz = n.N("ShaderNodeAttribute"), n.N("ShaderNodeSeparateXYZ")
        a.attribute_name = "leaf"
        n.L(a.outputs["Vector"], xyz.inputs[0])
        off, along, edge = M("ABSOLUTE", xyz.outputs[0], 0), xyz.outputs[1], M("ABSOLUTE", xyz.outputs[2], 0)
        gap = .042 if not FLYER else .085
        saw = M("ABSOLUTE", M("SUBTRACT", M("FRACT", M("DIVIDE", M("SUBTRACT", along, M("MULTIPLY", off, .8)), gap), 0), .5), 0)
        flesh = n.step(M("SUBTRACT", .5, saw), .02, .32)
        net = n.N("ShaderNodeTexVoronoi")
        net.feature = "DISTANCE_TO_EDGE"
        net.inputs["Scale"].default_value = 170 if not FLYER else 95
        n.L(a.outputs["Vector"], net.inputs["Vector"])
        cell = n.step(net.outputs[0], .02, .16)
        mid = n.step(off, .002, .016)
        lit = M("MULTIPLY", M("MULTIPLY", flesh, mid), M("ADD", .62, M("MULTIPLY", cell, .38)))
        rim = n.step(edge, .86, 1.0)
        h = M("ADD", M("MULTIPLY", M("MULTIPLY", flesh, mid), .0022), M("ADD", M("MULTIPLY", cell, .00035), M("MULTIPLY", n.mid, .0006)))

        def color(t):
            t = n.mix(M("MULTIPLY", n.step(n.coarse, .35, .65), .35), t, (*srgb("#456f27"), 1))
            t = n.mix(M("MULTIPLY", lit, .80), t, (*srgb("#93b944"), 1))
            return n.mix(M("MULTIPLY", rim, .45), t, (*srgb("#b3bd5e"), 1))
        return {"height": h, "color": color}
    # Rain and rust run down from the seams: streaks stretched along the height.
    amount = .0011 if m in (PAINT, TRIM) else .0005
    h = n.math("ADD", n.math("MULTIPLY", n.mid, amount), n.math("MULTIPLY", n.fine, amount * .35))
    if m not in (PAINT, TRIM):
        return {"height": h}
    squash, tex = n.N("ShaderNodeMapping"), n.N("ShaderNodeTexNoise")
    squash.inputs["Scale"].default_value = (34, 34, 2.2)
    tex.inputs["Scale"].default_value, tex.inputs["Detail"].default_value = 1, 4
    n.L(n.co, squash.inputs[0]), n.L(squash.outputs[0], tex.inputs["Vector"])
    streak = n.math("MULTIPLY", n.step(tex.outputs[0], .52, .72), n.math("MULTIPLY", n.step(n.coarse, .38, .6), .55))
    dark = "#3a3429" if not FLYER else "#2b3138"
    return {"height": h, "color": lambda t: n.mix(streak, t, (*srgb(dark), 1))}


mesh = join(parts, name + "_mesh")
weather_bake(mesh, wear=1.0, grime=1.25, wear_width=.005, detail=surface_detail)
rig = armature(name, bones)
skin(mesh, rig)
export(name, [rig])

studio()
key_lights(1.1)
shot(name + "_front", (1.9, 4.6, 1.5), (0, 0, .93), 58)
shot(name + "_back", (-2.3, -4.3, 1.8), (0, 0, .95), 58)
shot(name + "_face", (.7, 2.0, 1.55), (0, 0, 1.33), 58, (900, 900))
shot(name + "_legs", (1.6, 1.7, .55), (0, .05, .5), 50, (900, 900))
