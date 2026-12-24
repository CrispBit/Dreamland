"""Makes the example levels. They are ordinary levels afterwards: change them in Blender.

    tools/level/make.sh playground|practice [--force]
"""
import math
import os
import random
import sys

import bpy
from mathutils import Matrix, Vector, noise

import bl_ext.user_default.dreamland_level as level

ROOT = level.parts.ROOT
put = level.parts.put
which, *flags = sys.argv[sys.argv.index("--") + 1:]
OUT = os.environ.get("LEVEL_FILE") or os.path.join(ROOT, "levels", which + ".blend")
if os.path.exists(OUT) and "--force" not in flags:
    sys.exit(f"{OUT} is there already, and may have been changed by hand. --force makes it again.")
LIBRARY = [os.path.join(ROOT, "levels", f"library_{n}.blend") for n in ("nature", "walls", "lab")]
pretty = all(map(os.path.exists, LIBRARY))

bpy.context.preferences.filepaths.save_version = 0        # no .blend1 beside it
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
scene = bpy.context.scene
rnd = random.Random(5)


def material(name, colour, rough=.9):
    m = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value, b.inputs["Roughness"].default_value = (*colour, 1), rough
    return m


def fetch(kind, name):
    """A datablock out of the library, linked."""
    have = getattr(bpy.data, kind).get(name)
    if have:
        return have
    for file in LIBRARY:
        with bpy.data.libraries.load(file, link=True) as (src, to):
            if name in getattr(src, kind):
                setattr(to, kind, [name])
        if getattr(to, kind):
            return getattr(to, kind)[0]
    raise KeyError(f"the library has no {name}")


def surface(name, colour):
    return fetch("materials", name) if pretty else material(name, colour)


CONCRETE, WOOD = surface("tile_concrete", (.30, .30, .28)), surface("tile_wood", (.28, .19, .11))


def link(ob, at=(0, 0, 0), turn=0.0, scale=(1, 1, 1)):
    scene.collection.objects.link(ob)
    ob.location, ob.rotation_euler, ob.scale = at, (0, 0, math.radians(turn)), scale
    return ob


def piece(name, at, turn=0.0, scale=(1, 1, 1)):
    """A piece of the library, its solids with it."""
    if not pretty:
        return None
    ob = bpy.data.objects.new(name, None)
    ob.instance_type, ob.instance_collection, ob.empty_display_size = "COLLECTION", fetch("collections", name), .3
    return link(ob, at, turn, scale)


def mesh(name, verts, faces, mat, tile=2.0, smooth=False):
    """With the texture laid on from whichever side a face looks to, `tile` metres to a picture."""
    me = bpy.data.meshes.new(name)
    me.from_pydata(verts, [], faces)
    me.materials.append(mat)
    uv = me.uv_layers.new(name="UVMap")
    for p in me.polygons:
        p.use_smooth = smooth
        n = p.normal
        i = max(range(3), key=lambda k: abs(n[k]))
        a, b = [(1, 2), (0, 2), (0, 1)][i]
        for l in p.loop_indices:
            c = me.vertices[me.loops[l].vertex_index].co
            uv.data[l].uv = (c[a] / tile, c[b] / tile)
    return bpy.data.objects.new(name, me)


def block(name, size, at, mat=None, turn=0.0, bevel=.02):
    """A box you can see and bump into. It stands on `at`."""
    x, y, z = (s / 2 for s in size)
    vs = [(a * x, b * y, c * z + z) for a in (-1, 1) for b in (-1, 1) for c in (-1, 1)]
    ob = link(mesh(name, vs, [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)], mat or CONCRETE), at, turn)
    if bevel:
        m = ob.modifiers.new("bevel", "BEVEL")
        m.width, m.segments = bevel, 2
    return put(ob, "Solid")


def empty(name, at, half=None, turn=0.0):
    ob = bpy.data.objects.new(name, None)
    ob.empty_display_type, ob.empty_display_size = ("CUBE", 1) if half else ("PLAIN_AXES", .3)
    return link(ob, at, turn, half or (1, 1, 1))


def ground(name, x0, x1, y0, y1, height, mix, step=.5):
    """A height map as a mesh. `mix` is how much of it is dirt, fallen leaves and stones, the rest is grass."""
    nx, ny = round((x1 - x0) / step), round((y1 - y0) / step)
    at = [(x0 + i * step, y0 + j * step) for i in range(nx + 1) for j in range(ny + 1)]
    f = [(i * (ny + 1) + j, (i + 1) * (ny + 1) + j, (i + 1) * (ny + 1) + j + 1, i * (ny + 1) + j + 1) for i in range(nx) for j in range(ny)]
    ob = mesh(name, [(x, y, height(x, y)) for x, y in at], f, material("ground", (.10, .11, .05)), smooth=True)
    c = ob.data.color_attributes.new("mix", "FLOAT_COLOR", "POINT")
    for i, p in enumerate(at):
        c.data[i].color = (*(min(max(k, 0), 1) for k in mix(*p)), 1)
    ob.data.color_attributes.active_color = ob.data.color_attributes["mix"]
    ob.data.color_attributes.render_color_index = ob.data.color_attributes.find("mix")
    return put(link(ob), "Ground")


def ease(x, lo, hi):
    x = min(max((x - lo) / (hi - lo), 0), 1)
    return x * x * (3 - 2 * x)


def near(x, y, x0, y0, x1, y1):
    return math.hypot(max(x0 - x, 0, x - x1), max(y0 - y, 0, y - y1))


def wave(x, y, size, seed=0):
    return noise.noise(Vector((x / size, y / size, seed + .5)))


def light(name, kind, at, energy, colour, reach=None, shadow=False, toward=None):
    d = bpy.data.lights.new(name, kind)
    d.energy, d.color, d.use_shadow = energy, colour, shadow
    if reach:
        d.use_custom_distance, d.cutoff_distance = True, reach
    ob = link(bpy.data.objects.new(name, d), at)
    if toward is not None:
        ob.rotation_euler = (Vector(toward) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    return ob


def playground():
    """Every part you can walk about with, once."""
    PIT = (-11, -7, -7, -3)
    RING = Vector((0, 22, 0))

    def height(x, y):
        hills = .9 + 1.1 * wave(x, y, 7, 3) + .25 * wave(x, y, 2.1, 5)
        # Level where things stand.
        k = min(ease(near(x, y, -13, -16, 14, 8), 0, 5), ease((Vector((x, y)) - RING.xy).length, 11.5, 17), ease(near(x, y, -3, 4, 3, 24), 0, 4))
        return max(hills, 0) * k - 2.6 * (1 - ease(near(x, y, *PIT), .2, .9))

    def mix(x, y):
        path = max(0, 1.2 - abs(x + .6 * wave(0, y, 6, 1)) / 1.6) if y < 24 else 0
        trod = max(0, 1.2 - (Vector((x, y)) - RING.xy).length / 7)
        pit = 1 - ease(near(x, y, *PIT), .2, 1.4)
        return max(path, trod) + .3 * wave(x, y, 1.3, 16), .5 * wave(x, y, 2.4, 14) + .1, pit * 1.3 + .3 * wave(x, y, .9, 12)
    ground("ground", -26, 26, -18, 38, height, mix)

    put(empty("start", (0, -11.5, 0)), "Spot")
    put(empty("arena", (0, 9.5, 0)), "Spot")

    # Stairs up to a deck, and two ways down: a gentle ramp, and one that is a solid itself.
    for i in range(5):
        block(f"stair_{i}", (2.2, .42, .28 * (i + 1)), (7, -11 + .42 * i, 0))
    block("deck", (4.2, 3, 1.4), (7, -7.4, 0))
    w = mesh("ramp", [(-1.1, 0, 0), (1.1, 0, 0), (1.1, 4, 0), (-1.1, 4, 0), (-1.1, 0, 1.4), (1.1, 0, 1.4)],
             [(3, 2, 1, 0), (0, 1, 5, 4), (4, 5, 2, 3), (1, 2, 5), (0, 4, 3)], CONCRETE)
    put(link(w, (6, -5.9, 0)), "Ground")
    s = mesh("wedge", [(-.9, 0, 0), (.9, 0, 0), (.9, 2.4, 0), (-.9, 2.4, 0), (-.9, 0, 1.4), (.9, 0, 1.4)],
             [(3, 2, 1, 0), (0, 1, 5, 4), (4, 5, 2, 3), (1, 2, 5), (0, 4, 3)], CONCRETE)
    put(link(s, (8.1, -5.9, 0)), "Solid")

    # Walls that do not line up with anything.
    for i, (x, y, turn) in enumerate(((-4.5, -9.5, 20), (-6.5, 0, 45), (-3.6, 3.4, 70))):
        if pretty:
            piece(("wall_foot", "wall_ruin", "wall_foot_b")[i], (x, y, 0), turn, (1, 1, .8))
        else:
            block(f"wall_{i}", (3, .6, 3), (x, y, 0), turn=turn)

    # Two walls to jump up between, and the key at the top.
    for s_ in (-1, 1):
        block(f"shaft_{'left' if s_ < 0 else 'right'}", (.6, 3, 6), (12 + s_ * 1.6, 2, 0))
    block("shaft_back", (3.8, .6, 5.2), (12, 3.8, 0))
    key = piece("key", (12, 3.8, 5.9)) or link(mesh("key", [(-.1, -.02, 0), (.1, -.02, 0), (0, .02, .3), (0, .05, 0)], [(0, 1, 2), (1, 3, 2), (3, 0, 2), (0, 3, 1)], WOOD), (12, 3.8, 5.5))
    if key.type == "MESH":
        put(key, "Item", event="key")

    # A hut that the key opens. Behind it, the way out: back to the start.
    hut = Vector((-10, 5, 0))
    for name, size, at in (("hut_left", (.3, 4, 2.9), (-1.9, 2)), ("hut_right", (.3, 4, 2.9), (1.9, 2)), ("hut_back", (4.1, .3, 2.9), (0, 4)),
                           ("hut_front_left", (1.3, .3, 2.9), (-1.4, 0)), ("hut_front_right", (1.3, .3, 2.9), (1.4, 0))):
        block(name, size, hut + Vector((*at, 0)))
    block("hut_roof", (4.6, 4.8, .2), hut + Vector((0, 2, 2.9)))
    door("hut_door", hut + Vector((-.72, 0, 0)), 1.44, "key")
    put(empty("inside", hut + Vector((0, 1.4, 1)), (1.6, .8, 1)), "Zone", event="inside", once=True)
    put(empty("way_out", hut + Vector((0, 3.2, 1)), (1.6, .5, 1)), "Exit", level="playground", spot="start")
    light("hut_lamp", "POINT", hut + Vector((0, 2, 2.4)), 60, (1, .55, .2), 6)

    # A pit to be put back from, and a door in a wall that opens by itself.
    put(empty("pit", (-9, -5, -2), (2.2, 2.2, .7)), "Reset", spot="start")
    for s_ in (-1, 1):
        block(f"gate_{'left' if s_ < 0 else 'right'}", (3.4, .5, 3), (s_ * 2.45, 5.5, 0))
    door("gate", Vector((-.72, 5.5, 0)), 1.44, "")
    put(empty("arrived", (0, 8, 1), (2, 1, 1)), "Zone", event="arrived")

    ring = empty("ring", RING)
    put(put(ring, "Ring"), "Foe", who="Robot", skill="Normal")

    light("sun", "SUN", (9, -11, 14), 27.8, (1, .75, .45), shadow=True, toward=(0, 0, 0))
    light("path_lamp", "POINT", (-2.6, 4.6, 2.6), 90, (1, .52, .15), 9)
    put(scene, "Air", bottom=-8.0, fog=260.0)
    if pretty:
        dress(height, RING, PIT)


def door(name, hinge, width, event):
    if pretty:
        d = piece("door_plank", hinge)
        leaf = unpack(d)          # so that it can listen for this level's event
        leaf.name = name
        return put(leaf, "Door", opens_on=event)
    x = width / 2
    leaf = link(mesh(name, [(a, b, c) for a in (0, width) for b in (-.04, .04) for c in (.02, 2.5)],
                     [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)], WOOD), hinge)
    s = empty(name + "_solid", (x, 0, 1.25), (x, .1, 1.25))
    s.parent = leaf
    put(s, "Solid")
    return put(leaf, "Door", opens_on=event)


def unpack(inst):
    """Make the objects of one placed piece real, and give back the first."""
    c, m = inst.instance_collection, level.shape.world(inst)
    copies = {o: o.copy() for o in c.all_objects}
    for o, n in copies.items():
        scene.collection.objects.link(n)
        if o.parent in copies:
            n.parent = copies[o.parent]
        else:
            n.matrix_basis = m @ level.shape.world(o)
    bpy.data.objects.remove(inst)
    return next(n for o, n in copies.items() if o.parent is None)


def scatter(names, n, where, free, height, size=(.8, 1.2), sink=0.0, flat=False):
    """Pieces here and there, only where `free` says so. `flat` ones lie along the ground."""
    x0, x1, y0, y1 = where
    for _ in range(n * 12):
        if n == 0:
            return
        x, y = rnd.uniform(x0, x1), rnd.uniform(y0, y1)
        if not free(x, y):
            continue
        n -= 1
        k = rnd.uniform(*size)
        ob = piece(rnd.choice(names), (x, y, height(x, y) - sink), rnd.uniform(0, 360), (k, k, k))
        if flat:
            e = .8
            up = Vector((height(x - e, y) - height(x + e, y), height(x, y - e) - height(x, y + e), 2 * e))
            ob.rotation_mode = "QUATERNION"
            ob.rotation_quaternion = up.to_track_quat("Z", "Y") @ Matrix.Rotation(rnd.uniform(0, 6.3), 3, "Z").to_quaternion()


def dress(height, ring, pit):
    """What grows, and what lies about. Nothing in anybody's way."""
    built = ((4.5, -11.8, 10, -1), (9.5, -.5, 14.5, 5), (-13, 4, -7, 10.5), (-5, 4.6, 5, 6.4), pit,
             (-6.5, -11, -2.5, -8), (-8, -1.8, -5, 1.8), (-5, 1.6, -2.4, 5.2))

    def free(gap, path):
        return lambda x, y: (all(near(x, y, *b) > gap for b in built) and (Vector((x, y)) - ring.xy).length > 11 + gap
                             and abs(x + .6 * wave(0, y, 6, 1)) > path)
    inside, all_ = (-15, 15, -16.5, 12), (-24, 24, -16.5, 36)
    scatter(["turf_patch"], 110, inside, free(1.2, 2.6), height, (.9, 1.1), .01, True)
    scatter(["turf_patch"], 60, all_, free(1.2, 2.6), height, (.9, 1.2), .01, True)
    scatter(["grass"], 60, all_, free(.7, 2.0), height, (.7, 1.2), .03)
    scatter(["fern", "broad"], 34, all_, free(1.0, 2.6), height, (.7, 1.2), .04)
    rim = lambda x, y: free(3, 5)(x, y) and near(x, y, -15, -14, 15, 14) > 0
    scatter(["tree", "tree_tall"], 14, all_, rim, height, (.8, 1.1), .1)
    scatter(["boulder", "rock", "chunk_a", "slab"], 14, all_, rim, height, (.8, 1.4), .12)
    # What is left of a wall, behind the start.
    for i, name in enumerate(("wall_ruin", "wall_section", "wall_section", "wall_section", "wall_section", "wall_ruin")):
        piece(name, (-7.5 + 3 * i, -17, height(-7.5 + 3 * i, -17) - .1))
    for at, turn in (((2.6, 7.4, 0), 12), ((3.7, 8.2, 0), 50), ((10.2, -9, 0), 5)):
        piece("crate", at, turn)
    piece("wall_lamp", (-2.6, 5.25, 2.5))
    bpy.data.objects.remove(bpy.data.objects["path_lamp"])          # that one brings its own


def disc(name, radius, thick, top, mat, side=None, n=64, chamfer=.06, at=(0, 0)):
    """A round slab, its top at `top`."""
    ring = lambda r, z: [(r * math.cos(k * math.tau / n), r * math.sin(k * math.tau / n), z) for k in range(n)]
    vs = ring(radius - chamfer, 0) + ring(radius, -chamfer) + ring(radius, -thick)
    faces = [tuple(range(n)), tuple(reversed(range(2 * n, 3 * n)))]
    faces += [(j * n + k, (j + 1) * n + k, (j + 1) * n + (k + 1) % n, j * n + (k + 1) % n) for j in (0, 1) for k in range(n)]
    ob = mesh(name, vs, faces, mat)
    if side:
        ob.data.materials.append(side)
        for p in list(ob.data.polygons)[1:]:
            p.material_index = 1
    uv = ob.data.uv_layers[0]
    for p in list(ob.data.polygons)[2:]:            # round the edge, not across it
        for i, l in enumerate(p.loop_indices):
            z = ob.data.vertices[ob.data.loops[l].vertex_index].co.z
            k = (p.index - 2) % n + (i in (2, 3))
            uv.data[l].uv = (k * math.tau / n * radius / 2, z / 2)
    return link(ob, (*at, top))


def practice():
    """A battle stage: a round paved floor on top of a broken tower, over the trees."""
    stone = surface("tile_stone", (.33, .32, .29))
    R = 10.0
    put(empty("floor", (0, 0, 0)), "Stage", radius=R)
    disc("floor_top", R, .5, 0, stone, CONCRETE)
    disc("floor_under", R - .5, 1.0, -.5, CONCRETE)
    disc("tower", R - 1.6, 20, -1.5, CONCRETE, n=20)
    for i, (x, y, z, r) in enumerate(((-5.2, -1.5, 2.7, 2.1), (5.2, -1.5, 2.7, 2.1), (0, 2.4, 5.2, 1.8))):
        put(empty(f"platform_{i}", (x, y, z)), "Platform", radius=r)
        disc(f"platform_{i}_boards", r, .16, z, WOOD, n=40, chamfer=.03, at=(x, y))
        disc(f"platform_{i}_rim", r - .12, .16, z - .16, CONCRETE, n=40, chamfer=.03, at=(x, y))

    low = -17.0
    def height(x, y):
        return low + 1.6 * wave(x, y, 11, 2) + .4 * wave(x, y, 3, 4) + 5 * ease(math.hypot(x, y), 26, 44)
    ob = ground("ground", -48, 48, -48, 48, height, lambda x, y: (.35 + .5 * wave(x, y, 5, 1), .4 + .6 * wave(x, y, 4, 2), .5 * wave(x, y, 3, 3)), step=2)
    level.parts.drop(ob, "Ground")            # only to look at: nobody gets down there
    if pretty:
        # Panels round the tower, some of them gone, and what grows on it.
        r = R - 1.35
        n = 17
        for j in range(3):
            for i in range(n):
                a = (i + .5 * (j % 2)) * math.tau / n
                if rnd.random() < .12 + .1 * j:
                    continue
                name = "wall_high_b" if rnd.random() < .3 else "wall_high"
                piece(name, (r * math.cos(a), r * math.sin(a), -5.35 - 3.8 * j), math.degrees(a) + 90)
        for i in range(16):
            a = rnd.uniform(0, math.tau)
            piece(rnd.choice(("vine", "creeper", "creeper")), ((R + .06) * math.cos(a), (R + .06) * math.sin(a), -.12), math.degrees(a) + 90)
        out = lambda lo, hi: lambda x, y: lo < math.hypot(x, y) < hi
        scatter(["tree", "tree_tall"], 60, (-44, 44, -44, 44), out(14, 44), height, (.9, 1.3), .2)
        scatter(["fern", "broad", "grass"], 90, (-34, 34, -34, 34), out(11, 34), height, (1, 1.9), .05)
        scatter(["boulder", "chunk_a", "chunk_b", "slab"], 24, (-24, 24, -24, 24), out(11, 24), height, (1.2, 2.4), .2)
    light("sun", "SUN", (-10, -9, 13), 27.0, (1, .78, .52), shadow=True, toward=(0, 0, 0))
    put(scene, "Air", sky="Day", fog=260.0, music="fight")


{"playground": playground, "practice": practice}[which]()
for ob, what in level.check.check(scene):
    print(f"LEVEL {which}: {ob.name + ': ' if ob else ''}{what}")
bpy.ops.outliner.orphans_purge(do_local_ids=True, do_recursive=True)
bpy.ops.wm.save_as_mainfile(filepath=OUT, compress=True)
bpy.ops.file.make_paths_relative()
bpy.ops.wm.save_mainfile(compress=True)
print(f"LEVEL {which}: {len(scene.objects)} objects, {os.path.getsize(OUT) / 1e6:.1f} MB")
