"""Outside the laboratory: overgrown ground between old walls, boxes, a shaft to wall jump up, and the
second's house with its yard. Origin is the centre of the yard, +Y leads from the lab to the house.

The walls, rubble and rock are pieces from kit.py, boards are cut from the wood sheet in nature.py, and
the ground is a height map with a mix painted on it that `ground.wesl` turns into grass, dirt, leaves and
stones. Rules place the plants and the rubble.

This only leaves the pieces and where they go in .cache/pieces. `tools/level/make.sh` turns those into the
level library and `levels/outside.blend`, with the solids and the named spots from here, so what you see and
what you stand on come from the same numbers. Those are in Bevy's axes (x, z up as y, -y as z).
"""
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
from mathutils import noise
import nature

reset()
import kit
from kit import baked

rnd = random.Random(7)
WALL = material("old_concrete", "#8a8b84", 0.9)
CAP = material("wall_cap", "#6c6e69", 0.85)
ROOF = material("roof", "#4a4f57", 0.6, 0.4)
SIDE = material("siding", "#74654f", 0.8)
TRIM = material("house_trim", "#cfc8b8", 0.7)
FRAME = material("frame", "#2b2f35", 0.5, 0.7)
WOOD = material("crate", "#8b6b43", 0.8)
STEEL = material("steel", "#a3a8ad", 0.3, 0.95)
BRASS = material("brass", "#b98a3a", 0.3, 0.9)
LAMP = material("lamp_warm", "#ffc98a", 0.3, emit=9)
GLASS = material("window_glass", "#0d1114", 0.10)
CLOTH = material("curtain", "#8d8570", 0.95)
IRON = material("iron", "#3a3734", 0.7, 0.7)
BOOKS = [material(f"book_{i}", c, .85) for i, c in enumerate(("#5b3a32", "#40503f", "#39465a", "#786a48", "#4b4648"))]
# In the game the ground is painted by ground.wesl. The picture is for previews.
GROUND = material("ground", "#4c4a30", 0.95)
TILED, BARK, LEAF = nature.ground_material(), nature.bark_material(), nature.leaf_material()
for m in (WOOD, SIDE, TRIM, GLASS, CLOTH):
    m["wear"] = 0.0
LOW = -6.0          # the lab's ground, the yard is at 0
X = 6.5             # half width of the lower path
LAB_Y, CLIFF_Y = -56.0, -20.0
solids, spots, fields = [], [], []
only = os.environ.get("BAKE_ONLY")       # bake just that one, so they can be done side by side
if only in kit.PIECES:
    kit.bake(only)
    sys.exit(0)
kits = {} if only else {n: kit.bake(n) for n in kit.PIECES}
fars = {n: kit.far(ob) for n, ob in kits.items() if n in ("foot_a", "foot_b", "high_a", "high_b", "ruin", "pillar", "cap")}
placed = []          # everything that is a copy of something: kit pieces and plants


def put(src, loc, scale=(1, 1, 1), rot=(0, 0, 0)):
    if only:
        return None
    ob = bpy.data.objects.new(f"{src.data.name}_{len(placed)}", src.data)      # shared mesh: one copy in the file
    bpy.context.collection.objects.link(ob)
    ob.location, ob.scale, ob.rotation_euler = loc, scale, rot
    placed.append(ob)
    return ob


def solid(x0, y0, z0, x1, y1, z1):
    solids.append((min(x0, x1), min(z0, z1), min(-y0, -y1), max(x0, x1), max(z0, z1), max(-y0, -y1)))


def spot(label, x, y, z):
    spots.append((label, x, z, -y))


def block(name, a, b, mat, bevel=.02, hard=True):
    """Box between two corners, solid by default."""
    a, b = Vector(a), Vector(b)
    if hard:
        solid(*a, *b)
    return box(name, [abs(v) for v in (b - a)], (a + b) / 2, mat, bevel)


ruins = []           # where a wall has lost its top, and which way is inside


def old_wall(a, b, z0, z1, thick, broken=.0, inside=(0, 0), far=False, hard=True, rows=None):
    """A run of cast panels between pillars, with a capping stone. Some have lost their tops."""
    a, b = Vector((*a, 0)), Vector((*b, 0))
    d = (b - a).normalized()
    n = max(1, round((b - a).length / kit.W))
    w = (b - a).length / n
    ang = math.atan2(d.y, d.x)
    rows = rows or max(1, round((z1 - z0) / kit.H))
    h = (z1 - z0) / rows
    use = fars if far else kits
    deep = thick / kit.T
    for i in range(n if not only else 0):
        c = a + d * w * (i + .5)
        ruin = rnd.random() < broken
        for j in range(rows):
            top = j == rows - 1
            name = "ruin" if ruin and top else rnd.choice(("foot_a", "foot_b") if j == 0 else ("high_a", "high_b"))
            put(use[name], (c.x, c.y, z0 + h * j), (w / kit.W, deep, h / kit.H), (0, 0, ang + math.pi * rnd.randrange(2)))
        if ruin:
            ruins.append((c, Vector((*inside, 0)), z0))
        else:
            put(use["cap"], (c.x, c.y, z1 - .02), (w / kit.W, (thick + .3) / 1.1, .9), (0, 0, ang + math.pi * rnd.randrange(2)))
    for i in range(n + 1 if not only else 0):
        c = a + d * w * i
        for j in range(rows):
            put(use["pillar"], (c.x, c.y, z0 + h * j), (.9, (thick + .24) / 1.04, (h + (.06 if j == rows - 1 else 0)) / kit.H), (0, 0, ang + math.pi * rnd.randrange(2)))
    if not hard:
        return
    lo, hi = Vector((min(a.x, b.x), min(a.y, b.y))), Vector((max(a.x, b.x), max(a.y, b.y)))
    k = thick / 2
    if abs(d.x) > .5:
        solid(lo.x, lo.y - k, z0, hi.x, hi.y + k, z1 + 6)
    else:
        solid(lo.x - k, lo.y, z0, hi.x + k, hi.y, z1 + 6)


def ease(x, lo, hi):
    x = min(max((x - lo) / (hi - lo), 0), 1)
    return x * x * (3 - 2 * x)


def wave(x, y, size, seed=0):
    return noise.noise(Vector((x / size, y / size, seed + .5)))


def terrain(name, x0, x1, y0, y1, at, mix, shade=lambda x, y: 1, step=.25, field=True):
    """Ground at the height at(x, y). mix gives how much of it is dirt, fallen leaves and rubble, the
    rest is grass. Those are painted on the corners, and the game blends its pictures by them."""
    bm = bmesh.new()
    nx, ny = round((x1 - x0) / step), round((y1 - y0) / step)
    col, plain_ = bm.verts.layers.float_color.new("mix"), bm.verts.layers.float_color.new("tint")
    grid = []
    for i in range(nx + 1):
        row = []
        for j in range(ny + 1):
            x, y = x0 + (x1 - x0) * i / nx, y0 + (y1 - y0) * j / ny
            v = bm.verts.new((x, y, at(x, y)))
            dirt, leaves, stone = (min(max(k, 0), 1) for k in mix(x, y))
            dark = shade(x, y)
            v[col] = (dirt, leaves, stone, dark)
            c = Vector((.74, 1.0, .58)).lerp(Vector((1.0, .78, .60)), dirt).lerp(Vector((.74, .60, .46)), leaves).lerp(Vector((.95, .93, .9)), stone)
            v[plain_] = (*(c * (.86 + .28 * wave(x, y, 4.3, 8)) * dark), 1)
            row.append(v)
        grid.append(row)
    for i in range(nx):
        for j in range(ny):
            bm.faces.new((grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]))
    uv = bm.loops.layers.uv.new("UVMap")
    for f in bm.faces:
        f.smooth = True
        for l in f.loops:
            l[uv].uv = (l.vert.co.x / nature.TILE, l.vert.co.y / nature.TILE)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    me.materials.append(GROUND)
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    if field:       # what the game stands on: a point every half metre, rows along Bevy's x
        nx, nz = round((x1 - x0) * 2), round((y1 - y0) * 2)
        fields.append((x0, -y1, .5, nx + 1, nz + 1, [at(x0 + i * .5, y1 - j * .5) for j in range(nz + 1) for i in range(nx + 1)]))
    return ob


def way(y):
    """Where the path runs, winding between the walls."""
    return 1.5 * math.sin(y * .19 + .4) * ease(y, LAB_Y + 1, LAB_Y + 6) * ease(-y, -CLIFF_Y + 2, -CLIFF_Y + 8)


def low_path(x, y):
    return max(0, 1 - abs(x - way(y) + .5 * wave(x, y, 2.1)) / 1.9)


def near(x, y, x0, y0, x1, y1):
    """Distance to a rectangle."""
    return math.hypot(max(x0 - x, 0, x - x1), max(y0 - y, 0, y - y1))


GY = -38.5                                                  # the gate
BOXES = ((2.6, -46.2, .65), (-.2, -44.0, .65), (-3.6, -42.0, .9))
LEVEL = [(x - s, y - s, x + s, y + s) for x, y, s in BOXES] + [      # built on, so it was made flat
    (-.8, LAB_Y - 2, .8, LAB_Y + 1.6), (-X, CLIFF_Y - 1.4, X, CLIFF_Y + 4), (X - .6, GY - 2.5, X + 2, GY + 2.5)]


def low_ground(x, y):
    """Banks up to the walls, a rise on the way to the cliff, and a trodden dip along the path."""
    free = min(ease(near(x, y, *q), .15, 1.9) for q in LEVEL)
    bank = ease(abs(x - way(y)), 1.2, 5.6) * (.85 + .5 * wave(x, y, 3.7, 2))
    rise = .75 * math.exp(-((y + 30) / 4.2) ** 2) + .30 * wave(0, y, 5.0, 4) + .16
    return LOW + free * (max(bank + rise + .10 * wave(x, y, 1.6, 6), -.05) - .07 * low_path(x, y)) + .012 * wave(x, y, .8, 9) - .012


def low_dark(x, y):
    """Light has trouble getting in beside walls and boxes."""
    d = min([X - abs(x), y - LAB_Y, abs(CLIFF_Y - y) if abs(x) > 1.5 else 9] + [near(x, y, *q) for q in LEVEL[:3]])
    return .55 + .45 * ease(d, -.1, .8)


fallen = []          # where rubble has come down: x, y, how far it spread


def stony(x, y):
    return max((1.15 - math.hypot(x - a, y - b) / r_ for a, b, r_ in fallen), default=0) + .5 * wave(x, y, .9, 12)


def low_mix(x, y):
    path = low_path(x, y)
    side = ease(abs(x), 3.2, X - .3)
    leaves = side * (.55 + 1.3 * wave(x, y, 2.4, 14)) + .25 * wave(x, y, 1.1, 15)
    return path * 1.5 - .25 + .35 * wave(x, y, 1.3, 16), leaves, max(stony(x, y), 1.1 - near(x, y, X - .6, GY - 2, X, GY + 2) / 1.3 + .5 * wave(x, y, .8, 12))


# --- the lower path ---------------------------------------------------------
solid(-X - 2, LAB_Y - 2, LOW - 2, X + 2, CLIFF_Y + 6, LOW - .4)
old_wall((-X - .5, LAB_Y), (-X - .5, CLIFF_Y), LOW, 1.6, 1.0, .35, (1, 0))
old_wall((X + .5, LAB_Y), (X + .5, -41), LOW, 1.6, 1.0, .3, (-1, 0))
old_wall((X + .5, -36), (X + .5, CLIFF_Y), LOW, 1.6, 1.0, .3, (-1, 0))
# The front of the laboratory.
old_wall((-X, LAB_Y - .3), (-.76, LAB_Y - .3), LOW, 0, .8)
old_wall((.76, LAB_Y - .3), (X, LAB_Y - .3), LOW, 0, .8)
walls = [box("lintel", (1.6, .8, 6 - 2.5), (0, LAB_Y - .3, LOW + 2.5 + (6 - 2.5) / 2), WALL, .02)]
solid(-.8, LAB_Y - .7, LOW + 2.5, .8, LAB_Y + .1, 4)
solid(-.8, LAB_Y - 1.0, LOW, .8, LAB_Y - .2, LOW + 3)     # the door shuts behind him
spot("lab_door", 0, LAB_Y - .25, LOW)
spot("start", 0, LAB_Y + 2.8, LOW)

# The cliff: retaining walls with a shaft between them.
S = 1.55
for a, b in ((-X, -S - .5), (S + .5, X)):
    old_wall((a, CLIFF_Y), (b, CLIFF_Y), LOW, -.1, 1.2)
solids[-1] = solids[-1][:4] + (0.0,) + solids[-1][5:]
solids[-2] = solids[-2][:4] + (0.0,) + solids[-2][5:]
for s in (-1, 1):
    old_wall((s * (S + .6), CLIFF_Y - .5), (s * (S + .6), CLIFF_Y + 3.4), LOW, -.02, 1.0, hard=False)
    solid(s * S, CLIFF_Y - .6, LOW, s * (S + 1.2), CLIFF_Y + 3.4, 0)
    for z in range(5):   # scuffed bands inside the shaft say "here"
        walls.append(box("scuff", (.05, 2.2, .16), (s * (S - .025), CLIFF_Y + 1.2, LOW + 1.0 + z * 1.05), CAP, .01))
old_wall((-S - .1, CLIFF_Y + 3.6), (S + .1, CLIFF_Y + 3.6), LOW, -.02, 1.2, hard=False)
solid(-S, CLIFF_Y + 3.0, LOW, S, CLIFF_Y + 4.2, 0)
spot("shaft", 0, CLIFF_Y - 1.0, LOW)

# A gate nobody has opened in a long time, with a microphone set in the wall above it.
walls += [box("gate_jamb", (1.5, .8, 8.6), (X + .6, GY + s * 2.9, LOW + 4.3), WALL, .05) for s in (-1, 1)]
walls.append(box("gate_head", (1.5, 6.6, 1.5), (X + .6, GY, LOW + 7.6), WALL, .05))
solid(X - .2, GY - 3.4, LOW, X + 1.6, GY + 3.4, 7)
gate = []
for s in (-1, 1):
    gate.append(box("door", (.22, 2.4, 6.7), (X + .55, GY + s * 1.24, LOW + 3.4), FRAME, .03))
    for z in range(6):
        gate.append(box("strap", (.30, 2.3, .14), (X + .52, GY + s * 1.24, LOW + .7 + z * 1.1), STEEL, .02))
    for y in range(4):
        gate.append(box("bar", (.28, .10, 6.4), (X + .52, GY + s * (.35 + y * .6), LOW + 3.4), FRAME, .015))
gate += [box("mic_plate", (.10, .62, .62), (X - .17, GY, LOW + 7.55), FRAME, .03),
         rod("mic", (X - .20, GY, LOW + 7.55), (X - .30, GY, LOW + 7.55), .19, STEEL, bevel=.02, segs=32),
         ball("mic_grille", (X - .28, GY, LOW + 7.55), .165, FRAME, (.5, 1, 1))]
for k in range(-3, 4):
    z = LOW + 7.55 + k * .04
    gate.append(cable("wire", [(X - d, GY + y, z) for d, y in ((.29, -.14), (.37, -.12), (.37, .12), (.29, .14))], .006, STEEL, sides=1, steps=4))

# Crates up to the key. The last step needs the second jump.
WOOD_SHEET = nature.wood_material()
def damp(foot, tall=.7):
    """Darker and greener toward the ground."""
    def f(p):
        k = ease(p.z - foot, -.05, tall)
        return .50 + .50 * k, .53 + .47 * k, .42 + .58 * k
    return f
timber = nature.Timber(random.Random(31), damp(LOW, .5))
def crate(x, y, z, s, _):
    """Planks on a frame, nailed. A few have shrunk or slipped."""
    c, r_ = Vector((x, y, z + s / 2)), timber.rnd
    timber.board((s * .86, s * .86, s * .86), c, "pine", bevel=0, tone=.10)
    n = round(s / .19)
    w = s * .97 / n
    for face in range(4):
        R = Matrix.Rotation(face * math.pi / 2, 3, "Z")
        for i in range(n):
            size = (s * .96, .022, w - .006 - .008 * r_.random())
            tilt_ = Matrix.Rotation(r_.gauss(0, .004), 3, "Y")
            timber.board(size, c + R @ Vector((0, s * .455 + .004 * r_.random(), -s * .485 + w * (i + .5))), "pine", R @ tilt_, .004)
        for i in (-1, 1):
            timber.board((s * .11, .030, s * .998), c + R @ Vector((i * s * .435, s * .485, 0)), "pine", R, .005, .74 + .2 * r_.random())
        for i in (-1, 1):
            timber.board((s * .755, .030, s * .11), c + R @ Vector((0, s * .485, i * s * .435)), "pine", R, .005, .74 + .2 * r_.random())
        long = s * .755 * 1.28
        timber.board((long, .026, s * .10), c + R @ Vector((0, s * .483, 0)), "pine", R @ Matrix.Rotation(math.radians(45) * (1 if face % 2 else -1), 3, "Y"), .005, .74 + .2 * r_.random())
        for i in (-1, 1):
            for j in (-1, 1):
                for k in ((.025, .018), (-.02, -.022)):
                    nails.append(rod("nail", c + R @ Vector((i * s * .435 + k[0], s * .498, j * s * .435 + k[1])), c + R @ Vector((i * s * .435 + k[0], s * .5035, j * s * .435 + k[1])), .0055, FRAME, segs=6))
    for i in range(n):
        timber.board((s * .985, w - .006, .024), c + Vector((0, -s * .485 + w * (i + .5), s * .488)), "pine", None, .004)
    h = s * .5
    solid(x - h, y - h, z, x + h, y + h, z + s)
nails = []
crate(2.6, -46.2, LOW, 1.3, 0)
crate(-.2, -44.0, LOW, 1.3, 0)
crate(-.2, -44.0, LOW + 1.3, 1.2, 0)
for z in range(3):
    crate(-3.6, -42.0, LOW + z * 1.8, 1.8, 0)
crates = timber.done("crates", [WOOD_SHEET])
spot("key", -3.6, -42.0, LOW + 5.4 + .55)
spot("boxes", 1.2, -46.5, low_ground(1.2, -46.5))

# --- the yard and the house ---------------------------------------------------
def yard_flat(x, y):
    inside = ease(math.hypot(x, y), 12.6, 19)
    path = ease(abs(x), 3.0, 5.4) if y < 0 else 1
    house = ease(near(x, y, -5.2, 9, 5.2, 21), .5, 3)
    cliff = ease(y - CLIFF_Y, 4, 10)      # level where it meets the cliff top
    return min(inside, path, house, cliff)
def high_ground(x, y):
    k = yard_flat(x, y)
    hill = 1.0 + 1.5 * wave(x, y, 7.5, 21) + .35 * wave(x, y, 2.2, 22) + .06 * max(math.hypot(x, y) - 18, 0)
    return max(hill, .05) * k + .012 * wave(x, y, .8, 9) - .012
def yard_worn(x, y):
    """The way in from the cliff to the door, and the ground they train on."""
    line = .9 * math.sin(y * .31) * ease(abs(y - 13), 1, 5) * ease(y - CLIFF_Y, 4, 8)
    trod = max(0, 1.15 - abs(x - line + .5 * wave(x, y, 2.3, 31)) / 1.35) if y < 13.2 else 0
    ring = max(0, 1.25 - math.hypot(x, y) / 6.5 + 1.5 * wave(x, y, 2.6, 32) + .5 * wave(x, y, 1.0, 35)) * .75
    return max(trod, ring)
def high_mix(x, y):
    r_ = math.hypot(x, y)
    trees = ease(r_, 12.5, 18) * ease(near(x, y, -5, 13, 5, 21), .4, 2.5)
    leaves = trees * (.75 + 1.1 * wave(x, y, 3.0, 33)) + .55 * wave(x, y, 1.7, 34) - .12
    by_house = 1 - ease(near(x, y, -4.9, 13.3, 4.9, 20.4), .05, .75)      # drip line under the roof
    return yard_worn(x, y) * 1.25 - .15 + .3 * wave(x, y, 1.2, 16), leaves, max(stony(x, y), by_house * .9 + .3 * wave(x, y, .7, 12))
def high_dark(x, y):
    return .5 + .5 * ease(near(x, y, -4.75, 13.45, 4.75, 20.15), -.1, .9)
solid(-40, CLIFF_Y + 4, -2, 40, 40, -.4)
solid(-40, CLIFF_Y - .6, -2, -S, CLIFF_Y + 4, 0)
solid(S, CLIFF_Y - .6, -2, 40, CLIFF_Y + 4, 0)
for s in (-1, 1):       # keeps you on the way to the yard
    solid(s * 5.5, CLIFF_Y - 1, 0, s * 7, -11, 9)
    solid(s * 15, -14, 0, s * 17, 20, 9)

HY = 13.6
house = []
H = house.append
boards = nature.Timber(random.Random(47), damp(0, 1.1))
hw, hd, hh = 4.6, 6.4, 3.3
def lap(x0, x1, y, z0, z1, axis="x"):
    """Overlapping boards."""
    n = round((z1 - z0) / .19)
    r_ = boards.rnd
    for i in range(n):
        z = z0 + (i + .5) * (z1 - z0) / n
        a, end = min(x0, x1), max(x0, x1)
        while a < end - .02:             # a wall is many boards, their ends staggered
            b = min(a + 1.4 + 2.2 * r_.random(), end)
            if end - b < .5:
                b = end
            size, loc = (b - a - .004, .026, (z1 - z0) / n + .022), ((a + b) / 2, y, z)
            r = Matrix.Rotation(.10, 3, "X") @ Matrix.Rotation(r_.gauss(0, .0015), 3, "Y")
            if axis == "y":
                r = Matrix.Rotation(math.pi / 2 * (1 if y < 0 else -1), 3, "Z") @ r
                loc = (y, (a + b) / 2, z)
            elif y > HY + 1:
                r = Matrix.Rotation(math.pi, 3, "Z") @ r
            boards.board(size, loc, "siding", r, .004)
            a = b
lap(-hw, -.78, HY, .25, hh)
lap(.78, hw, HY, .25, hh)
lap(-.78, .78, HY, 2.6, hh)
lap(HY, HY + hd, -hw, .25, hh, "y")
lap(HY, HY + hd, hw, .25, hh, "y")
lap(-hw, hw, HY + hd, .25, hh)
H(box("footing", (2 * hw + .3, hd + .3, .3), (0, HY + hd / 2, .10), CAP, .03))
for i in range(40):
    x = -hw + .12 + i * (2 * hw - .24) / 39
    boards.board((hd - .1, (2 * hw - .24) / 39 - .004, .04), (x, HY + hd / 2, .27), "pine", Matrix.Rotation(math.pi / 2, 3, "Z"), .003, .9 + .3 * boards.rnd.random())
for a, b, w_ in ((-hw + .04, HY + .035, 2 * (hw - .82)), (.82, HY + .035, 0)):      # inside, behind the boards
    H(box("lining", (hw - .86, .02, hh - .3), ((a + (-.82 if a < 0 else hw - .04)) / 2, b, hh / 2 + .15), FRAME, 0))
lap(hw - .1, -hw + .1, HY + hd - .06, .28, hh)            # what the open door shows of the room
def away(size, loc, kind, turn=0.0, tone=None):
    boards.board(size, loc, kind, Matrix.Rotation(turn, 3, "Z"), .006, tone)
Y = HY + hd - .30
for x in (-1.75, .35):                                    # shelves on the far wall
    away((.04, .30, 1.95), (x, Y, 1.27), "pine", 0, .8)
for z in (.55, 1.0, 1.45, 1.90, 2.24):
    away((2.1, .30, .035), (-.70, Y, z), "pine", 0, .85)
r_ = random.Random(77)
for z in (.57, 1.02, 1.47, 1.92):
    x = -1.70
    while x < .28:
        w_, h_ = r_.uniform(.022, .055), r_.uniform(.19, .29)
        if r_.random() < .10:
            x += r_.uniform(.08, .25)
            continue
        H(box("book", (w_, .20, h_), (x + w_ / 2, Y - .03 + r_.uniform(-.02, .02), z + h_ / 2), BOOKS[r_.randrange(5)], .002))
        x += w_ + .002
away((1.3, .7, .05), (1.15, HY + 3.3, 1.0), "pine")          # a table, and the lamp on it
for a in (-.58, .58):
    for b in (-.28, .28):
        away((.06, .06, .72), (1.15 + a, HY + 3.3 + b, .63), "pine", 0, .8)
H(rod("table_lamp", (1.2, HY + 3.3, 1.02), (1.2, HY + 3.3, 1.30), .018, IRON))
H(rod("table_shade", (1.2, HY + 3.3, 1.28), (1.2, HY + 3.3, 1.46), .15, CLOTH, r2=.09))
H(ball("table_bulb", (1.2, HY + 3.3, 1.30), .05, LAMP))
for s in (-1, 1):
    H(box("lining", (.02, hd - .06, hh), (s * (hw - .035), HY + hd / 2, hh / 2 + .1), FRAME, 0))
for s in (-1, 1):
    for y in (HY, HY + hd):
        boards.board((.20, .20, hh), (s * hw, y, hh / 2 + .1), "paint", None, .008, 1)
    # Windows, dark behind.
    H(box("window", (1.5, .02, 1.2), (s * 2.7, HY - .032, 1.75), GLASS, .003))
    for e, wide in ((-1, .46 if s < 0 else .30), (1, .34 if s < 0 else .52)):          # curtains, not quite drawn
        bm = bmesh.new()
        n, rows_ = 40, []
        for z in (2.36, 1.75, 1.15):
            k = 1.0 - .16 * (z == 1.75)
            rows_.append([bm.verts.new((s * 2.7 + e * (.75 - wide * k * i / n), HY - .049 - .007 * math.sin(i * 1.15 + z), z)) for i in range(n + 1)])
        for a, b in zip(rows_, rows_[1:]):
            for i in range(n):
                f = bm.faces.new((a[i], b[i], b[i + 1], a[i + 1]))
        me = bpy.data.meshes.new("curtain")
        bm.normal_update()
        if sum(f.normal.y for f in bm.faces) > 0:
            bmesh.ops.reverse_faces(bm, faces=bm.faces)
        bm.to_mesh(me)
        me.materials.append(CLOTH)
        c_ = bpy.data.objects.new("curtain", me)
        bpy.context.collection.objects.link(c_)
        H(c_)
    for k in (-1, 0, 1):
        boards.board((.045 if k == 0 else .10, .05 if k == 0 else .07, 1.25), (s * 2.7 + k * .76, HY - .075, 1.75), "paint", None, .006, .95)
    for z in (1.12, 1.75, 2.38):
        boards.board((1.52, .045, .045) if z == 1.75 else (1.74, .08, .11), (s * 2.7, HY - .075, z), "paint", None, .006, .95)
    boards.board((1.86, .16, .045), (s * 2.7, HY - .11, 1.05), "paint", None, .006, 1)
# One slanted roof, high at the front, as drawn.
slope = math.atan2(1.5, hd)
rl = hd / math.cos(slope) + 1.7
rc = Vector((0, HY + hd / 2 - .1, hh + .84))
H(box("roof", (2 * hw + 1.3, rl, .14), rc, ROOF, .02, rot=Matrix.Rotation(-slope, 3, "X")))
for i in range(16):
    x = -hw - .55 + i * (2 * hw + 1.1) / 15
    H(box("seam", (.035, rl, .06), rc + Vector((x, 0, .09)), ROOF, .006, rot=Matrix.Rotation(-slope, 3, "X")))
for i in range(3):
    boards.board(((2 * hw + 1.3) / 3 - .004, .045, .235), ((i - 1) * (2 * hw + 1.3) / 3, HY - .93, hh + 1.68), "paint", None, .006, .92 + .1 * i % 2)
for i in range(15):       # rafter ends under the eaves
    boards.board((.06, .95, .14), (-hw + .1 + i * (2 * hw - .2) / 14, HY - .44, hh + 1.565), "siding", Matrix.Rotation(-slope, 3, "X"), .005, .6)
tri = [(0, 0), (hd, 0), (0, 1.5)]
for s in (-1, 1):
    H(plate("gable", tri, .08, SIDE, Matrix.Translation((s * hw, HY, hh)) @ Matrix(((0, 0, 1), (1, 0, 0), (0, 1, 0))).to_4x4(), .004))
lap(-hw, hw, HY, hh, hh + 1.5)
H(box("step", (2.0, .8, .14), (0, HY - .55, .07), CAP, .02))
H(rod("lamp_arm", (1.15, HY, 2.35), (1.15, HY - .22, 2.42), .018, FRAME))
H(ball("lamp", (1.15, HY - .24, 2.33), .075, LAMP))
H(rod("lamp_shade", (1.15, HY - .24, 2.36), (1.15, HY - .24, 2.47), .14, FRAME, r2=.04))
# What somebody who lives here has about: a stove inside, so its pipe, wood for it, a barrel for the rain, a seat.
top_ = lambda y: rc.z - math.tan(slope) * (y - rc.y)
H(rod("pipe", (3.1, HY + 4.4, top_(HY + 4.4) - .1), (3.1, HY + 4.4, top_(HY + 4.4) + 1.25), .10, IRON, segs=24))
H(rod("collar", (3.1, HY + 4.4, top_(HY + 4.4) + .02), (3.1, HY + 4.4, top_(HY + 4.4) + .16), .19, IRON, r2=.11, segs=24))
H(rod("cap", (3.1, HY + 4.4, top_(HY + 4.4) + 1.33), (3.1, HY + 4.4, top_(HY + 4.4) + 1.47), .19, IRON, r2=.03, segs=24))
for a in range(3):
    c_, s_ = math.cos(a * 2.09) * .085, math.sin(a * 2.09) * .085
    H(rod("strut", (3.1 + c_, HY + 4.4 + s_, top_(HY + 4.4) + 1.2), (3.1 + c_, HY + 4.4 + s_, top_(HY + 4.4) + 1.36), .008, IRON, segs=6))
r_ = random.Random(5)
for row in range(6):                                       # split logs, ends to the yard
    for i in range(13 - (row % 2)):
        g = r_.uniform(.095, .125)
        x, z = -3.72 + .125 * i + .06 * (row % 2) + r_.uniform(-.01, .01), .09 + .108 * row
        boards.board((g, .40 + r_.uniform(-.03, .03), g), (x, HY - .30 + r_.uniform(-.025, .025), z), "siding", Matrix.Rotation(r_.uniform(0, 1.57), 3, "Y") @ Matrix.Rotation(r_.gauss(0, .03), 3, "Z"), .012, r_.uniform(.62, 1.0))
for x in (-3.85, -2.10):
    boards.board((.07, .07, .95), (x, HY - .30, .47), "siding", None, .006, .7)
bx, by = -4.95, HY - .50
for i in range(18):
    a = math.tau * i / 18
    for z, r0, tilt in ((.25, .315, .10), (.70, .315, -.10)):
        boards.board((.112, .024, .47), (bx + r0 * math.cos(a), by + r0 * math.sin(a), z), "siding", Matrix.Rotation(a + math.pi / 2, 3, "Z") @ Matrix.Rotation(tilt, 3, "X"), .003, .55 + .2 * r_.random())
for z, r0 in ((.10, .315), (.36, .350), (.60, .350), (.86, .315)):
    H(lathe("hoop", [(r0, 0), (r0 + .008, 0), (r0 + .008, .045), (r0, .045), (r0, 0)], IRON, loc=(bx, by, z), segs=40))
H(rod("water", (bx, by, .85), (bx, by, .86), .29, GLASS, segs=36))
for k in range(2):
    away((1.7, .17, .045), (2.7, HY - .62 + .19 * k, .46), "pine", 0, .85 + .1 * k)
for x in (2.05, 3.35):
    away((.07, .34, .44), (x, HY - .53, .22), "pine", 0, .7)
solid(-3.9, HY - .55, 0, -2.0, HY, .75)
solid(bx - .33, by - .33, 0, bx + .33, by + .33, .95)
solid(1.85, HY - .72, 0, 3.55, HY - .32, .48)
solid(-hw, HY - .1, 0, -.62, HY + hd, 6)
solid(.62, HY - .1, 0, hw, HY + hd, 6)
solid(-.7, HY + .3, 0, .7, HY + 1, 6)
spot("house_door", 0, HY, .20)
spot("porch", 0, HY - 1.6, 0)
spot("yard", 0, 0, 0)
spot("top", 0, CLIFF_Y + 4.5, 0)

# Outer walls again behind everything: walls upon walls.
boards = boards.done("house_boards", [WOOD_SHEET])
for a, b in (((-26, 30), (26, 30)), ((-26, -8), (-26, 30)), ((26, -8), (26, 30))):
    old_wall(a, b, -1, 8.5, 1.2, .45, far=True, rows=3)
old_wall((-30, 42), (30, 42), -1, 17, 1.6, .25, far=True, rows=5)

done = []
for parts, name, size, wear, scale, detail in (
        (walls + gate, "gate", 2048, .8, 2, nature.concrete(LOW, 1.6)), (nails, "nails", 64, .6, 2, None),
        (house, "house", 2048, .3, 2, nature.concrete(0, 5))):
    if not only or only == name:
        done.append(baked(join(parts, name), size, wear, scale, detail))
if only:
    sys.exit(0)
done += [crates, boards]

# What came off the walls lies under where it was, and has rolled a little way down the bank.
for c, inward, z0 in ruins:
    if inward.length == 0 or abs(c.y - GY) < 4 or c.y < LAB_Y + 3 or near(c.x, c.y, *LEVEL[2]) < 4.5:
        continue
    fallen.append((c.x + inward.x * 1.0, c.y, 1.7))
    for i in range(9):
        name = ("chunk_a", "slab", "chunk_b", "chunk_b", "stones", "chunk_a", "chunk_b", "stones", "rock")[i]
        out_ = .85 + (.5 + .22 * i) * rnd.random()
        x, y = c.x + inward.x * out_, c.y + rnd.gauss(0, .75)
        s = .7 + .5 * rnd.random()
        lean = (.5 if name == "slab" else .35) * rnd.random() * inward.x
        put(kits[name], (x, y, low_ground(x, y) - .08 * s), (s, s, s), (rnd.gauss(0, .2), -lean, rnd.random() * 6.28))
        if name in ("chunk_a", "slab"):
            k = .42 * s
            solid(x - k, y - k, LOW, x + k, y + k, low_ground(x, y) + (.28 if name == "slab" else .52) * s)

low = terrain("ground_low", -X - 1, X + 1, LAB_Y - 2, CLIFF_Y + 3.5, low_ground, low_mix, low_dark)
high = terrain("ground_high", -30, 30, CLIFF_Y + 3.5, 34, high_ground, high_mix, high_dark)
ledge_mix = lambda x, y: (.7 - abs(x) * .22 + wave(x, y, 1.4, 16), .5 + wave(x, y, 1.6, 14), .8 - (y - CLIFF_Y) * .5)
def rim(x, y):
    return .9 * ease(abs(x), 6, 13) * (1 + wave(x, y, 5, 3)) - .015
ledge = [terrain("ledge", *((S + .1, X + 23.6) if s > 0 else (-X - 23.6, -S - .1)), CLIFF_Y - .5, CLIFF_Y + 3.5, rim, ledge_mix, field=False) for s in (-1, 1)]
grounds = [low, high] + ledge
done += grounds

# Rock in the banks of the yard, half buried and leaning with the hill.
c = 0
while c < 34:
    a, r_ = rnd.random() * 6.28, 13.2 + 11 * rnd.random()
    x, y = r_ * math.cos(a), r_ * math.sin(a)
    if y < -12 or near(x, y, -5.2, 12, 5.2, 21) < 1.2 or abs(x) < 4 and y < 0 or abs(x) > 25 or y > 29:
        continue
    name = rnd.choice(("boulder", "rock", "rock", "stones"))
    s = .7 + .9 * rnd.random()
    put(kits[name], (x, y, high_ground(x, y) - (.14 if name != "stones" else .02) * s), (s, s, s), (rnd.gauss(0, .15), rnd.gauss(0, .15), rnd.random() * 6.28))
    if name == "boulder" and abs(x) < 15.5:
        solid(x - .6 * s, y - .6 * s, 0, x + .6 * s, y + .6 * s, high_ground(x, y) + .8 * s)
    c += 1

# The key.
k = [rod("bow", (0, -.012, .16), (0, .012, .16), .085, BRASS, bevel=.004, segs=28), rod("shank", (0, 0, .09), (0, 0, -.17), .016, BRASS)]
for z in (-.10, -.155):
    k.append(box("bit", (.075, .016, .034), (.04, 0, z), BRASS, .003))
key = join(k, "key")
key.location = (-3.6, -42.0, LOW + 5.4 + .55)
done.append(key)

# --- plants -------------------------------------------------------------------
# Simpler plants used to be made here with the same numbers. Without these the garden would grow differently.
for i in range(606):
    rnd.random()
kinds = nature.plants(rnd, LEAF, BARK)

def grow(kind, x, y, z, lo=.8, hi=1.25, turn=None, lean=0):
    s = lo + (hi - lo) * rnd.random()
    return put(kinds[kind], (x, y, z), (s, s, s), (lean, 0, rnd.random() * 6.28 if turn is None else turn))

def clear(x, y, room):
    """Not inside a box, on the doorstep or in the shaft."""
    return all(near(x, y, *q) > room for q in LEVEL)
def along(a, b):
    return a + rnd.random() * (b - a)

for i in range(420):                                     # low path: thick up the banks, thin in the middle
    s = rnd.choice((-1, 1))
    x, y = s * (X - .15 - abs(rnd.gauss(0, 1.5))), along(LAB_Y + 1.2, CLIFF_Y - 1.2)
    if low_path(x, y) < .25 and clear(x, y, .1) and wave(x, y, 3, 41) > -.25:
        grow("grass", x, y, low_ground(x, y) - .01, .8, 1.5)
for i in range(90):                                      # ferns in company, where it is damp
    s = rnd.choice((-1, 1))
    x, y = s * (X - .4 - rnd.random() * 1.1), along(LAB_Y + 1.5, CLIFF_Y - 1.2)
    if clear(x, y, .5) and wave(x, y, 4, 42) > -.12:
        grow(rnd.choice(("fern", "fern", "fern", "broad")), x, y, low_ground(x, y) - .02, .6, 1.15)
for i in range(34):                                      # treetops over the walls
    s = rnd.choice((-1, 1))
    grow(rnd.choice(("tree", "tall")), s * (X + 3 + rnd.random() * 7), LAB_Y - 2 + rnd.random() * 34, LOW, .8, 1.3)
for i in range(46):                                      # creepers over the walls, in clumps
    s = rnd.choice((-1, 1))
    y = along(LAB_Y + 1.5, CLIFF_Y - 1.2)
    if abs(y - GY) < 3.6 and s > 0 or wave(s * 3, y, 5, 43) < -.10 or any(abs(y - c_.y) < 1.7 and c_.x * s > 0 and abs(c_.x) < X + 1 for c_, _, _ in ruins):
        continue
    grow(rnd.choice(("vine", "vine", "creeper")), s * (X - .17), y, 1.6 + .12, .8, 1.5, s * math.pi / 2)
for i in range(15):                                      # and off the cliff top
    x = rnd.choice((-1, 1)) * along(2.6, X - .5)
    grow(rnd.choice(("vine", "creeper")), x, CLIFF_Y - .77, .12, .7, 1.2, math.pi)
for i in range(7):
    grow("vine", rnd.choice((-1, 1)) * along(1.4, X - .6), LAB_Y + .24, .12, .8, 1.3, 0)
for i in range(34):                                      # the far walls carry whole curtains of it
    side = rnd.randrange(3)
    if side == 0:
        grow("vine", along(-24, 24), 30 - .77, 8.6, 1.8, 3.2, math.pi)
    else:
        s = 1 if side == 1 else -1
        grow("vine", s * (26 - .77), along(-6, 28), 8.6, 1.8, 3.2, s * math.pi / 2)
for i in range(16):
    x, y = along(-X + 1, X - 1), along(LAB_Y + 3, CLIFF_Y - 2)
    if clear(x, y, 1.4):
        grow("fallen", x, y, low_ground(x, y) - .03, .6, .95)

def around(n, kind, r0, r1, lo, hi, bunch=-1.0, sink=.03):
    c = 0
    while c < n:
        a, r = rnd.random() * 6.28, r0 + (r1 - r0) * rnd.random()
        x, y = r * math.cos(a), r * math.sin(a)
        if y < -14 or near(x, y, -5.0, 13, 5.0, 21) < .8 or (abs(x) < 3.6 and y < 0) or abs(x) > 25 or y > 29 or wave(x, y, 4.5, 44) < bunch:
            continue
        grow(kind, x, y, high_ground(x, y) - sink, lo, hi)
        c += 1
around(340, "grass", 10.8, 21, .8, 1.5, -.15)
around(85, "fern", 13, 22, .7, 1.4, -.05)
around(46, "broad", 14, 22, .8, 1.4, -.1)
around(32, "tree", 16.5, 24, .8, 1.25)
around(18, "tall", 18, 25, .9, 1.3)
around(20, "fallen", 13, 22, .7, 1.1, sink=.02)
for s in (-1, 1):
    for i in range(9):
        x, y = s * (5.2 + rnd.random() * 2), -18.5 + i * .85
        grow(rnd.choice(("fern", "broad")), x, y, (rim if y < CLIFF_Y + 3.5 else high_ground)(x, y) - .02, .9, 1.4)
    for i in range(6):                                   # against the house
        x = s * (4.75 + .25 * rnd.random())
        grow(rnd.choice(("grass", "fern", "grass")), x, along(HY + .3, HY + 6), 0, .6, .9)
        grow("grass", s * along(1.3, 4.5), HY - .16, 0, .5, .8)

# The yard's near side, left and right of the way up, so nobody sees where the ground ends. With chance
# of its own: everything else stays where it is.
rnd = random.Random(19)
for s in (-1, 1):
    old_wall((s * 26, -20), (s * 26, -8), -1, 8.5, 1.2, .3, far=True, hard=False, rows=3)
    solid(s * 25.4, -20.6, -2, s * 26.6, -8, 14)
    solid(s * 7, -20.6, -2, s * 26.6, -19.4, 14)
    old_wall((s * 26, -20), (s * 14, -20), -1, 8.5, 1.2, .3, far=True, hard=False, rows=3)
    old_wall((s * 14, -20), (s * 8, -20), -1, 5.3, 1.2, .8, far=True, hard=False, rows=2)
    for i in range(7):
        grow("vine", s * along(9, 25), -20 + .77, rnd.choice((4.6, 5.4, 6.2)), 1.4, 2.4, 0)
    for i in range(3):
        grow("vine", s * (26 - .77), along(-19, -9), 8.4, 1.6, 2.8, s * math.pi / 2)
    for i in range(9):
        x, y = s * along(8, 24), -20 + along(1.2, 3.6)
        grow(rnd.choice(("fern", "broad", "grass", "grass")), x, y, (rim if y < CLIFF_Y + 3.5 else high_ground)(x, y) - .02, .8, 1.4)

done += placed
grown = done[:]
def low_grass(x, y):
    if abs(x) > X - .3 or y > CLIFF_Y - .8:
        return 0
    k = low_mix(x, y)
    return 0 if not clear(x, y, .03) else .9 * (1 - min(max(*k, 0), 1)) ** 1.4
def yard_grass(x, y):
    if abs(x) < 5 and y > HY - .9 or abs(x) < .8 and y > HY - 1.2 or abs(x) < 1.4 and y < CLIFF_Y + 4.3:
        return 0
    return .95 * (1 - min(max(*high_mix(x, y), 0), 1)) ** 1.4
grown += nature.turf("low", -X, X, LAB_Y + .3, CLIFF_Y, low_ground, low_grass, rnd, LEAF)
grown += nature.turf("high", -18, 18, CLIFF_Y + 3.4, 18, high_ground, yard_grass, rnd, LEAF)
def paint(me, layer, mat):
    me.color_attributes.active_color = me.color_attributes[layer]
    me.color_attributes.render_color_index = me.color_attributes.find(layer)
    me.materials[0] = mat

for ob in grounds:
    paint(ob.data, "mix", GROUND)
patch = nature.turf("patch", -1.5, 1.5, -1.5, 1.5, lambda x, y: 0, lambda x, y: .9, random.Random(8), LEAF, 3)[0]
patch.name = patch.data.name = "turf_patch"
keep("outside", grown, solids=solids, spots=spots, fields=fields)

# One crate by itself, for other places.
timber, nails = nature.Timber(random.Random(12), damp(0, .4)), []
crate(0, 0, 0, 1.2, 0)
one = join([timber.done("crate", [WOOD_SHEET]), *nails], "crate")
one.data.color_attributes.active_color = one.data.color_attributes["tint"]
keep("kit", [*kits.values(), *kinds.values(), patch, one])

if os.environ.get("PREVIEW") != "0":
    for ob in [*kits.values(), *fars.values(), *kinds.values(), patch, one]:
        ob.hide_render = True
    for ob in grounds:          # the painted ground only shows in the game
        paint(ob.data, "tint", TILED)
    studio(floor=False, bg="#9fb6c4", strength=.9)
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    bpy.context.collection.objects.link(sun)
    sun.data.energy, sun.data.angle, sun.data.color = 3.0, .03, (1, .9, .75)
    sun.rotation_euler = (.75, .35, .4)
    shot("outside_path", (1.5, LAB_Y + 1.2, LOW + 2.4), (-.8, -40, LOW + 2.6), 24, (1600, 900))
    shot("outside_shaft", (2.5, -29, LOW + 2.2), (0, CLIFF_Y, LOW + 3.4), 24, (1600, 900))
    shot("outside_yard", (-7.5, -12.5, 4.2), (1.0, 9, 1.4), 24, (1600, 900))
