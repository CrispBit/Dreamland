"""The round synthetic: a ball that somebody steers from a distance. A tread runs round it like a tyre, so it can
roll wherever it is told to, with a lit hub on each side. Short arms and legs, which go back into the ball when
it curls up, a low head and an aerial for the remote.

blender -b --python art/round.py
Its bones are the ones in crates/fight/data/ball.ron.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
from common import _finish

reset()
SHELL = material("ball_shell", "#d9dbdc", 0.36, 0.0)
PANEL = material("ball_panel", "#4a5a74", 0.42, 0.0)
DARK = material("ball_frame", "#23262b", 0.45, 0.75)
STEEL = material("ball_steel", "#b4b9be", 0.24, 1.0)
RUBBER = material("ball_rubber", "#1a1b1e", 0.86)
GAP = material("ball_gap", "#0c0d0f", 0.9)
GLASS = material("ball_glass", "#0a0d13", 0.12)
CORE = material("energy", "#4f9dff", 0.3, emit=7)
for m in (GAP, GLASS):
    m["wear"], m["grime"] = 0.0, 0.2

C = Vector((0, 0, .78))          # the middle of the ball
R = .478                         # the shell; the tread stands out to .5
X = Vector((1, 0, 0))
parts = []
P = parts.append
B = "spine_02"

bones = {
    "root": (None, (0, 0, 0), (0, .15, 0)),
    "pelvis": ("root", (0, 0, .56), (0, 0, .64)),
    "spine_01": ("pelvis", (0, 0, .64), (0, 0, .78)),
    "spine_02": ("spine_01", (0, 0, .78), (0, 0, .92)),
    "spine_03": ("spine_02", (0, 0, .92), (0, 0, 1.10)),
    "neck_01": ("spine_03", (0, .06, 1.16), (0, .08, 1.24)),
    "head": ("neck_01", (0, .08, 1.24), (0, .08, 1.42)),
}


def across(profile, mat, side, name, bone=B, segs=96, angle=40):
    """Turn (radius, distance from the middle) round the axle, which goes from side to side."""
    ob = lathe(name, profile, mat, segs=segs, angle=angle)
    m = Matrix.Translation(C) @ (X * side).to_track_quat("Z", "Y").to_matrix().to_4x4()
    ob.data.transform(m)
    ob.vertex_groups.new(name=bone).add(range(len(ob.data.vertices)), 1.0, "REPLACE")
    P(ob)


def at(a, x, r=None):
    """A frame on the ball: a goes round the axle, 0 up and 90 forward, x is how far to the side.
    X of the frame is to the side, Y goes round, Z comes out."""
    r = R if r is None else r
    a = math.radians(a)
    ring = math.sqrt(max(r * r - x * x, 0))
    p = Vector((x, ring * math.sin(a), ring * math.cos(a)))
    n = p.normalized()
    y = Vector((0, math.cos(a), -math.sin(a)))
    s = y.cross(n).normalized()
    return Matrix.Translation(C + p) @ Matrix((s, n.cross(s), n)).transposed().to_4x4()


def screw(m, r=.008, mat=STEEL, bone=B):
    n, c = m.col[2].to_3d(), m.translation
    P(rod("washer", c - n * .004, c + n * .002, r * 1.55, DARK, segs=14, bone=bone))
    P(rod("screw", c, c + n * .006, r, mat, r2=r * .8, segs=6, bone=bone))


# --- the ball --------------------------------------------------------------------

W, HUB = .118, .395              # half the tread, and where the hub begins
arc = lambda x0, x1, r=R, n=26: [(math.sqrt(r * r - x * x), x) for x in [x0 + (x1 - x0) * i / n for i in range(n + 1)]]
for s in (-1, 1):
    # The shell in two rings with a dark groove between them.
    MID = .285
    across([(R - .030, W + .004)] + [(R - .012, W + .004)] + arc(W + .010, MID - .006) + [(math.sqrt(R * R - MID * MID) - .016, MID - .004)], SHELL, s, "shell")
    across(arc(MID - .012, MID + .012, R - .012, 4), GAP, s, "groove")
    across([(math.sqrt(R * R - MID * MID) - .022, MID + .004)] + arc(MID + .006, HUB) + [(math.sqrt(R * R - HUB * HUB) - .02, HUB)], PANEL, s, "ring")
    # The hub: a steel lip, a lit ring, and a cap with a hollow in it.
    e = math.sqrt(R * R - HUB * HUB)
    across([(e - .004, HUB - .01), (e - .004, HUB + .010), (e - .012, HUB + .015), (e - .026, HUB + .012), (e - .030, HUB - .01)], STEEL, s, "lip")
    across([(e - .028, HUB - .012), (e - .028, HUB + .003), (e - .072, HUB + .006), (e - .072, HUB - .012)], CORE, s, "light")
    across([(e - .070, HUB - .012), (e - .070, HUB + .016), (e - .080, HUB + .024), (.11, HUB + .032), (.10, HUB + .026), (.058, HUB + .010), (0, HUB + .010)], DARK, s, "hub")
    across([(.046, HUB + .006), (.046, HUB + .024), (.036, HUB + .032), (0, HUB + .034)], STEEL, s, "axle", segs=36)
    for i in range(6):
        a = math.radians(i * 60 + 30)
        d = Vector((0, math.sin(a), math.cos(a)))
        c = C + X * s * (HUB + .022) + d * .150
        P(rod("lug", c, c + X * s * .014, .016, STEEL, segs=6, bevel=.002, bone=B))
        # Spokes of light in the hollow say which way it turns.
        c = C + X * s * (HUB + .018)
        P(rod("spoke", c + d * .055, c + d * .096 + X * s * .010, .0065, CORE, segs=8, bone=B))
    # Seams across the shell, with screws along them.
    for i in range(6):
        a = i * 60 + 30
        P(cable("seam", [at(a, s * (W + .012 + (MID - W - .022) * k / 5), R - .0012).translation for k in range(6)], .0042, GAP, bone=B, sides=1, steps=2))
        for k in (.145, .262):
            for d in (-4.5, 4.5):
                screw(at(a + d, s * k), .0065)
    for i in range(12):
        screw(at(i * 30, s * .345), .0075)
    # A lit line in every second panel.
    for i in range(0, 6, 2):
        for k in (.20,):
            pts = [at(i * 60 + j, s * k, R + .0005).translation for j in range(-17, 18, 5)]
            P(cable("line", pts, .0052, CORE, bone=B, sides=2, steps=3))
        for j in (-19, 19):
            m = at(i * 60 + j, s * .20)
            P(rod("end", m.translation - m.col[2].to_3d() * .004, m.translation + m.col[2].to_3d() * .003, .010, DARK, segs=16, bone=B))

# The tread: a rubber belt with chevrons, between two steel rails.
across([(R - .034, -W), (R + .002, -W), (R + .006, -W + .008), (R + .006, W - .008), (R + .002, W), (R - .034, W)], RUBBER, 1, "belt", segs=120)
for s in (-1, 1):
    across([(R - .02, W - .001), (R + .004, W - .001), (R + .006, W + .003), (R + .001, W + .009), (R - .02, W + .009)], STEEL, s, "rail", segs=120)
N = 30
for i in range(N):
    for s in (-1, 1):
        a = (i + (.25 if s > 0 else -.25)) * 360 / N
        # The belt is cylindrical, so keep the whole tread parallel to the axle.
        m = at(a, 0, R + .006) @ Matrix.Translation((s * .054, 0, 0)) @ Matrix.Rotation(math.radians(24 * s), 4, "Z")
        P(box("lug", (.092, .034, .030), (0, 0, 0), RUBBER, .005, m, bone=B))

# --- the head --------------------------------------------------------------------

H = Vector((0, .08, 1.25))
P(lathe("collar", [(.0, -.05), (.185, -.05), (.196, -.02), (.196, .006), (.186, .016), (0, .016)], DARK, H, 64, bone="neck_01"))
dome = smooth_profile([(.178, .010), (.186, .035), (.180, .085), (.150, .135), (.095, .168), (0, .182)], 8)
P(lathe("dome", [(0, .010)] + dome, SHELL, H, 80, scale=(1, .95), bone="head", angle=60))
P(lathe("brim", [(.180, .008), (.192, .012), (.194, .022), (.186, .028), (.178, .026)], STEEL, H, 80, scale=(1, .95), bone="head"))


def on_head(deg, z, lift=0.0):
    """deg from the front. X along, Y up, Z out."""
    def spot(d, h):
        r = next((r0 + (r1 - r0) * (h - z0) / max(z1 - z0, 1e-9) for (r0, z0), (r1, z1) in zip(dome, dome[1:]) if z0 <= h <= z1), .18)
        t = math.radians(90 - d)
        return H + Vector((r * math.cos(t), .95 * r * math.sin(t), h))
    p = spot(deg, z)
    x = (spot(deg - 1, z) - spot(deg + 1, z)).normalized()
    y = (spot(deg, z + .01) - p).normalized()
    n = x.cross(y).normalized()
    return Matrix.Translation(p + n * lift) @ Matrix((x, n.cross(x), n)).transposed().to_4x4()


# A dark band of glass, with two lights behind it.
bm = bmesh.new()
rows = []
K = 28
for i in range(K + 1):
    t = i / K * 2 - 1
    half = .036 * (1 - abs(t) ** 6) ** .5 + .002
    rows.append([bm.verts.new(on_head(t * 66, .076 + half * q, lift).translation) for q, lift in ((-1, -.004), (-1, .005), (-.8, .009), (0, .011), (.8, .009), (1, .005), (1, -.004))])
for a, b in zip(rows, rows[1:]):
    for j in range(6):
        bm.faces.new((a[j], b[j], b[j + 1], a[j + 1]))
bm.faces.new(rows[0]), bm.faces.new(rows[-1])
P(_finish(bm, "glass", GLASS, bone="head", angle=50))
for s in (-1, 1):
    m = on_head(s * 22, .078, .011)
    pill = [(.0125 * math.cos(t) , .021 * math.sin(t)) for t in [math.tau * i / 28 for i in range(28)]]
    P(plate("eye", pill, .006, CORE, m, .0015, bone="head"))
    m = on_head(s * 90, .062)
    c, n = m.translation, m.col[2].to_3d()
    P(rod("ear", c - n * .01, c + n * .016, .034, PANEL, bevel=.004, segs=32, bone="head"))
    P(rod("ear2", c, c + n * .022, .019, STEEL, bevel=.003, segs=24, bone="head"))
P(cable("part", [on_head(d, .146, -.001).translation for d in range(0, 361, 12)], .0032, GAP, bone="head", sides=1, steps=2))
# The aerial.
a = H + Vector((.075, -.085, .128))
b = a + Vector((.030, -.050, .150))
P(rod("foot", a - (b - a) * .1, a + (b - a) * .16, .017, DARK, r2=.011, bevel=.002, segs=20, bone="head"))
P(rod("aerial", a, b, .0052, STEEL, r2=.0036, segs=12, bone="head"))
P(ball("tip", b, .0145, CORE, bone="head"))

# --- arms and legs ---------------------------------------------------------------


def tube(a, b, r0, r1, mat, bone, swell=0.0, name="tube", segs=36):
    a, b = Vector(a), Vector(b)
    L = (b - a).length
    prof = [(0, 0), (r0 * .86, 0)] + [(r0 + (r1 - r0) * t + swell * math.sin(math.pi * t), L * (.03 + .94 * t)) for t in [i / 10 for i in range(11)]] + [(r1 * .86, L), (0, L)]
    ob = lathe(name, prof, mat, segs=segs, angle=40)
    ob.data.transform(Matrix.Translation(a) @ (b - a).to_track_quat("Z", "Y").to_matrix().to_4x4())
    ob.vertex_groups.new(name=bone).add(range(len(ob.data.vertices)), 1.0, "REPLACE")
    P(ob)


def bellows(a, b, r, bone, n=5):
    a, b = Vector(a), Vector(b)
    for i in range(n):
        p, q = a.lerp(b, i / n), a.lerp(b, (i + 1) / n)
        P(rod("fold", p, q, r, RUBBER, segs=24, bevel=min((q - p).length * .32, .008), bone=bone))


for s, side in ((-1, "l"), (1, "r")):
    sh, el, ha = Vector((s * .42, 0, 1.0)), Vector((s * .66, .10, .80)), Vector((s * .72, .38, .66))
    U, L, F = f"upperarm_{side}", f"lowerarm_{side}", f"hand_{side}"
    d = (ha - el).normalized()
    bones[U], bones[L], bones[F] = ("spine_03", sh, el), (U, el, ha), (L, ha, ha + d * .12)
    P(ball("shoulder", sh, .082, DARK, bone=U))
    u = (el - sh).normalized()
    P(rod("cuff", sh + u * .045, sh + u * .085, .078, STEEL, bevel=.006, segs=32, bone=U))
    bellows(sh + u * .085, el - u * .015, .058, U)
    P(ball("elbow", el, .064, DARK, bone=L))
    tube(el + d * .03, ha - d * .035, .072, .086, SHELL, L, .010, "sleeve")
    P(rod("band", el + d * .10, el + d * .122, .0935, PANEL, bevel=.004, segs=36, bone=L))
    P(rod("lit", ha - d * .062, ha - d * .050, .0885, CORE, segs=36, bone=L))
    P(rod("wrist", ha - d * .036, ha + d * .002, .070, STEEL, bevel=.005, segs=32, bone=L))
    # A mitt: a palm, three thick fingers and a thumb.
    up = Vector((0, 0, 1))
    w = d.cross(up).normalized()
    up = w.cross(d).normalized()
    hand = Matrix.Translation(ha) @ Matrix((w, d, up)).transposed().to_4x4()
    P(box("palm", (.128, .100, .082), (0, 0, 0), DARK, .022, hand @ Matrix.Translation((0, .046, 0)), bone=F))
    P(box("back", (.092, .074, .016), (0, 0, 0), SHELL, .006, hand @ Matrix.Translation((0, .044, .044)), bone=F))
    for i in (-1, 0, 1):
        k = [hand @ Vector(v) for v in ((i * .043, .090, .010), (i * .046, .142, .004), (i * .044, .166, -.036))]
        P(ball("knuckle", k[0], .0255, STEEL, bone=F))
        P(rod("finger", k[0], k[1], .0225, DARK, r2=.021, segs=18, bone=F))
        P(ball("joint", k[1], .0225, DARK, bone=F))
        P(rod("fingertip", k[1], k[2], .021, RUBBER, r2=.017, segs=18, bevel=.005, bone=F))
    k = [hand @ Vector(v) for v in ((-s * .060, .030, -.010), (-s * .096, .070, -.022), (-s * .088, .106, -.040))]
    P(rod("thumb", k[0], k[1], .024, DARK, r2=.021, segs=18, bone=F))
    P(ball("thumbjoint", k[1], .0215, DARK, bone=F))
    P(rod("thumbtip", k[1], k[2], .020, RUBBER, r2=.016, segs=18, bevel=.005, bone=F))

    hip, kn, an = Vector((s * .17, 0, .46)), Vector((s * .19, .05, .27)), Vector((s * .20, 0, .08))
    T, S, F = f"thigh_{side}", f"calf_{side}", f"foot_{side}"
    bones[T], bones[S], bones[F] = ("pelvis", hip, kn), (T, kn, an), (S, an, an + Vector((0, .16, -.05)))
    P(ball("hip", hip, .090, DARK, bone=T))
    u = (kn - hip).normalized()
    bellows(hip + u * .055, kn - u * .02, .068, T, 4)
    P(ball("knee", kn, .072, DARK, bone=S))
    P(ball("kneecap", kn + Vector((0, .036, 0)), .052, PANEL, (.95, .7, 1.05), bone=S))
    d = (an - kn).normalized()
    tube(kn + d * .035, an + d * .010, .078, .096, SHELL, S, .006, "shin")
    P(rod("lit", an - d * .040, an - d * .028, .0965, CORE, segs=36, bone=S))
    # Boots, broad enough to carry it.
    x = s * .205
    st = [(-.120, .062, .070), (-.100, .088, .096), (-.04, .104, .124), (.03, .110, .122), (.10, .112, .100), (.165, .100, .080), (.205, .074, .062), (.222, .046, .052)]
    bm = bmesh.new()
    rings = []
    for y, hw, top in st:
        shoulder = .030 + (top - .030) * .4
        ring = [(-hw, .030), (-hw, shoulder), (-hw * .82, top * .84), (-hw * .40, top), (hw * .40, top), (hw * .82, top * .84), (hw, shoulder), (hw, .030)]
        rings.append([bm.verts.new((x + q, y, z)) for q, z in ring])
    for A, Q in zip(rings, rings[1:]):
        for k in range(8):
            bm.faces.new((A[k], A[(k + 1) % 8], Q[(k + 1) % 8], Q[k]))
    bm.faces.new(rings[0]), bm.faces.new(rings[-1])
    P(_finish(bm, "boot", SHELL, .012, 3, bone=F, angle=30))
    edge = [(hw * 1.05 + .004, y) for y, hw, _ in st]
    P(plate("sole", [(q, y) for q, y in edge] + [(-q, y) for q, y in reversed(edge)], .036, RUBBER, Matrix.Translation((x, 0, .018)), .006, bone=F))
    P(box("toecap", (.150, .050, .030), (x, .150, .078), PANEL, .010, bone=F))
    for q in (-1, 1):
        screw(Matrix.Translation((x + q * .1085, .03, .06)) @ Matrix.Rotation(q * math.pi / 2, 4, "Y"), .009, bone=F)

# --- surface -------------------------------------------------------------------


def surface_detail(m, n):
    if m in (GAP, GLASS):
        return None
    amount = {SHELL: .0006, PANEL: .0007, RUBBER: .0012}.get(m, .0004)
    h = n.math("ADD", n.math("MULTIPLY", n.mid, amount), n.math("MULTIPLY", n.fine, amount * .4))
    if m is not SHELL:
        return {"height": h}
    return {"height": h, "color": lambda t: n.mix(n.math("MULTIPLY", n.step(n.coarse, .45, .75), .22), t, (*srgb("#a7a59c"), 1))}


mesh = join(parts, "ball_mesh")
weather_bake(mesh, wear=.7, grime=.9, wear_width=.004, detail=surface_detail)
rig = armature("ball", bones)
skin(mesh, rig)
export("ball", [rig])

studio()
key_lights(1.0)
shot("ball_front", (1.9, 4.2, 1.5), (0, 0, .74), 58)
shot("ball_back", (-2.3, -3.9, 1.7), (0, 0, .74), 58)
shot("ball_face", (.6, 2.0, 1.50), (0, .08, 1.12), 58, (900, 900))
