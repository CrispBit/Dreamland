"""Pieces that places are put together from: wall panels, pillars, caps, fallen concrete and rock.

A wall panel is 3 m wide, 3.8 m tall and .8 m thick, standing on the origin and running along x. It
has a different face on each side, so turning one round gives another wall. Each piece carries its own
finely baked picture and is stored once, however many times a place uses it.

    PIECES[name](seed) makes the bare shape, bake(name) gives the finished one.
"""
import hashlib
import inspect
import os
import sys
from array import array

import numpy as np
from mathutils import noise

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
from common import _finish
import nature

if __name__ == "__main__":
    reset()

W, T, H = 3.0, .8, 3.8
WALL = material("old_concrete", "#8a8b84", 0.9)
CAP = material("wall_cap", "#6c6e69", 0.85)
BROKEN = material("aggregate", "#8d8577", 0.95)
REBAR = material("rebar", "#6b3a22", 0.9)
ROCK = material("rock", "#77756e", 0.9)
for m in (WALL, CAP, BROKEN, REBAR, ROCK):
    m["wear"] = 0.0


def rough(p, seed, size):
    """Noise from -1 to 1, about `size` metres across."""
    return noise.noise(Vector(p) / size + Vector((seed * 7.3, seed * 3.1, seed * 1.7)))


def panel(name, seed, spalls=(), top=None, w=W, t=T, h=H):
    """spalls: (side, x, z, radius) where the face has come off. top(x): height, if it is broken."""
    nx, nz, ny = round(w / .042), round(h / .042), 6
    bm = bmesh.new()

    def crown(x, y):
        if not top:
            return h
        return top(x) + rough((x, y, 0), seed, .5) * .22 + rough((x, y, 3), seed, .12) * .09

    def dent(x, z, side, high):
        """How far in the surface sits, and whether the skin is gone."""
        d = .007 + .007 * rough((x, side, z), seed, .9) + .003 * rough((x, side, z), seed + 1, .2)
        e = min(z, w / 2 - abs(x), h - z if not top else 9)
        chip = .030 + .05 * max(rough((x, side * 2, z), seed + 2, .22), 0)
        if e < chip:
            d += (chip - e) * .8
        raw = False
        for s, cx, cz, r in spalls:
            if s == side:
                q = 1 - math.hypot(x - cx, z - cz) / r + rough((x, side, z), seed + 3, r * .55) * .55
                if q > 0:
                    d += min(q * 7, 1) * .055 + .022 * (rough((x, side, z), seed + 4, .10) + .6)
                    raw = raw or q > .02
        if top and high - z < .10 + .10 * rough((x, side, 0), seed + 5, .2):
            d += .05
            raw = True
        return d, raw

    faces, raws = {}, {}
    for side in (-1, 1):
        for i in range(nx + 1):
            x = -w / 2 + w * i / nx
            for j in range(nz + 1):
                high = crown(x, side * t / 2)
                z = high * j / nz
                d, raw = dent(x, z, side, high)
                faces[side, i, j] = bm.verts.new((x, side * (t / 2 - d), z))
                raws[side, i, j] = raw

    def quad(vs, mat=0):
        bm.faces.new(vs).material_index = mat
    for side in (-1, 1):
        for i in range(nx):
            for j in range(nz):
                q = [(side, i, j), (side, i + 1, j), (side, i + 1, j + 1), (side, i, j + 1)]
                quad([faces[k] for k in (q if side < 0 else q[::-1])], int(sum(raws[k] for k in q) >= 2))

    def across(line, bend, mat):
        """Join the edge of one face to the other through the thickness."""
        rows = []
        for i, j in line:
            a, b = faces[-1, i, j], faces[1, i, j]
            row = [a]
            for k in range(1, ny):
                p = a.co.lerp(b.co, k / ny)
                row.append(bm.verts.new(p + bend(p)))
            rows.append(row + [b])
        for p, q in zip(rows, rows[1:]):
            for k in range(ny):
                quad((p[k], q[k], q[k + 1], p[k + 1]), mat)
    up = (lambda p: Vector((0, 0, crown(p.x, p.y) - p.z + rough(p, seed + 6, .16) * .07))) if top else (lambda p: Vector((0, 0, 0)))
    across([(i, nz) for i in range(nx + 1)], up, 1 if top else 0)
    for i in (0, nx):
        across([(i, j) for j in range(nz + 1)], lambda p: Vector((0, 0, 0)), 0)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    ob = _finish(bm, name, WALL, angle=50)
    ob.data.materials.append(BROKEN)
    # Flat stretches do not need all of this.
    mod = ob.modifiers.new("thin", "DECIMATE")
    mod.ratio = .16
    apply_modifiers(ob)
    bars = []
    rnd = random_(seed)
    for s, cx, cz, r in spalls:
        y = s * (t / 2 - .062)
        for k in range(-2, 3):
            half = math.sqrt(max(r * r - (k * .24) ** 2, 0)) * .95
            if half > .12:
                bars.append(rod("bar", (cx + k * .24, y, max(cz - half, .02)), (cx + k * .24, y, min(cz + half, h - .05)), .011, REBAR, segs=6))
                bars.append(rod("tie", (max(cx - half, -w / 2 + .03), y - s * .014, cz + k * .24), (min(cx + half, w / 2 - .03), y - s * .014, cz + k * .24), .008, REBAR, segs=6))
    if top:
        for k in range(8):
            x = -w / 2 + .25 + k * (w - .5) / 7
            z, y, a, l = top(x), rnd.choice((-1, 1)) * .27, rnd.random() * 6.28, .25 + .55 * rnd.random()
            bars.append(cable("bar", [(x, y, z - .5), (x, y, z + l * .4), (x + math.cos(a) * l * .25, y + math.sin(a) * l * .25, z + l * .8),
                                      (x + math.cos(a) * l * .6, y + math.sin(a) * l * .6, z + l * (.8 + .3 * rnd.random()))], .011, REBAR, sides=2, steps=3))
    return join([ob, *bars], name) if bars else ob


def random_(seed):
    import random
    return random.Random(seed)


def lump(name, seed, size, cuts, skin, inner, stretch=(1, 1, 1), keep=.45, wave=.12):
    """A block knocked into shape: flat breaks through a rough ball or a box."""
    rnd = random_(seed)
    bm = bmesh.new()
    if inner is skin:
        bmesh.ops.create_icosphere(bm, subdivisions=5, radius=1)
    else:
        bmesh.ops.create_cube(bm, size=1.5)
        bmesh.ops.subdivide_edges(bm, edges=bm.edges, cuts=18, use_grid_fill=True)
    cut = set()
    planes = []
    for _ in range(cuts):
        n = Vector((rnd.gauss(0, 1), rnd.gauss(0, 1), rnd.gauss(0, .8))).normalized()
        planes.append((n, (.50 + .28 * rnd.random()) if inner is skin else (.55 + .3 * rnd.random())))
    for v in bm.verts:
        for n, d in planes:
            over = v.co.dot(n) - d - (0 if inner is skin else .10 * rough(v.co, seed + 9, .35))
            if over > 0:
                v.co -= n * over
                cut.add(v)
    for v in bm.verts:
        k = wave if inner is skin else (wave if v in cut else .015)
        v.co += v.co.normalized() * (rough(v.co, seed, .55) * k + rough(v.co, seed + 1, .16) * k * .4)
    for f in bm.faces:
        f.material_index = int(inner is not skin and sum(v in cut for v in f.verts) >= 3)
    for v in bm.verts:
        v.co = Vector(c * s * size for c, s in zip(v.co, stretch))
    foot = min(v.co.z for v in bm.verts)
    for v in bm.verts:
        v.co.z -= foot
    ob = _finish(bm, name, skin, angle=32, recalc=False)
    if inner is not skin:
        ob.data.materials.append(inner)
    mod = ob.modifiers.new("thin", "DECIMATE")
    mod.ratio = keep
    apply_modifiers(ob)
    return ob


def chunk(name, seed, size, stretch, bars):
    ob = lump(name, seed, size, 5, WALL, BROKEN, stretch, .4)
    rnd, out = random_(seed), []
    for _ in range(bars):
        y, z, s = (rnd.random() - .5) * size * stretch[1] * .6, size * stretch[2] * (.5 + .5 * rnd.random()), rnd.choice((-1, 1))
        x = s * size * stretch[0] * .35
        out.append(cable("bar", [(x, y, z), (x + s * size * .3, y, z + .03), (x + s * size * .62, y + .08 * rnd.gauss(0, 1), z + .16 * rnd.random()),
                                 (x + s * size * .85, y + .15 * rnd.gauss(0, 1), z + .3 * rnd.random())], .011, REBAR, sides=2, steps=3))
    return join([ob, *out], name) if out else ob


def rocks(name, seed):
    """A few stones that have come to rest against each other."""
    rnd, out = random_(seed), []
    for i in range(6):
        s = (.24, .17, .13, .10, .08, .06)[i]
        o = lump("stone", seed * 10 + i, s, 9, ROCK, ROCK, (1.2, .9, .75), .05)
        a, d = i * 2.4 + rnd.random(), 0 if i == 0 else .22 + .16 * rnd.random()
        o.location = (math.cos(a) * d, math.sin(a) * d, -.02 - s * .2)
        o.rotation_euler = (0, 0, rnd.random() * 6)
        out.append(o)
    ob = join(out, name)
    bpy.ops.object.transform_apply(location=True, rotation=True)
    return ob


# Standing on the ground, higher up, and where the top has come down.
PIECES = {
    "foot_a": lambda n: panel(n, 1, [(1, 1.0, .35, .5)]),
    "foot_b": lambda n: panel(n, 2, [(-1, -.65, 1.25, .75), (1, .5, 2.9, .45)]),
    "high_a": lambda n: panel(n, 3, [(1, -.8, 3.2, .55)]),
    "high_b": lambda n: panel(n, 4, [(-1, .7, 1.9, .85), (1, -.2, .7, .5)]),
    "ruin": lambda n: panel(n, 5, [(1, .9, 1.4, .5)], top=lambda x: 2.75 + .55 * math.sin(x * 1.9 + .7) - .35 * (x > .35)),
    "pillar": lambda n: panel(n, 6, [(1, .1, 1.0, .20), (-1, -.1, 2.9, .22)], w=.46, t=1.04),
    "cap": lambda n: recap(panel(n, 7, [(1, .9, .16, .22), (-1, -.4, .10, .26)], w=3.04, t=1.1, h=.28)),
    "chunk_a": lambda n: chunk(n, 11, .62, (1.25, .9, .8), 4),
    "chunk_b": lambda n: chunk(n, 12, .36, (1.1, 1.0, .85), 2),
    "slab": lambda n: chunk(n, 13, .95, (1.1, .85, .17), 2),
    "boulder": lambda n: lump(n, 21, .78, 13, ROCK, ROCK, (1.25, 1.0, .85), .12),
    "rock": lambda n: lump(n, 22, .42, 11, ROCK, ROCK, (1.0, 1.25, .75), .10),
    "stones": lambda n: rocks(n, 23),
}
SIZE = {"pillar": 1024, "cap": 1024, "chunk_a": 1024, "chunk_b": 512, "slab": 1024, "boulder": 1024, "rock": 1024, "stones": 1024}


def recap(ob):
    for i, m in enumerate(ob.data.materials):
        if m.name.startswith("old_concrete"):
            ob.data.materials[i] = CAP
    return ob


def weathering(name):
    if name.startswith("foot"):
        return nature.concrete(0, H)
    if name in ("boulder", "rock", "stones"):
        return nature.rock
    if name in ("chunk_a", "chunk_b", "slab"):
        return nature.rubble
    return nature.concrete(-50, .28 if name == "cap" else H)


def baked(ob, size, wear, scale, detail, edge=.006):
    """Bake, or take the last bake if neither the shape nor the weathering has changed since."""
    size = int(size * float(os.environ.get("BAKE_SCALE", 1)))
    me = ob.data
    co, mat = array("f", bytes(12 * len(me.vertices))), array("i", bytes(4 * len(me.polygons)))
    me.vertices.foreach_get("co", co)
    me.polygons.foreach_get("material_index", mat)
    # Reversing a face changes both the bake and the cached mesh, but not its coordinates.
    corners = array("i", bytes(4 * len(me.loops)))
    me.loops.foreach_get("vertex_index", corners)
    source = inspect.getsource(nature).split("# --- weathering")[1] + inspect.getsource(weather_bake)
    if detail and detail.__module__ != "nature":
        source += inspect.getsource(detail)
    looks = [(m.name, m.get("wear"), *(tuple(s.default_value) if s.type == "RGBA" else s.default_value
              for s in (m.node_tree.nodes["Principled BSDF"].inputs[k] for k in ("Base Color", "Roughness", "Metallic")))) for m in me.materials]
    digest = hashlib.sha1(co)
    digest.update(corners)
    digest.update(mat)
    digest.update(repr((size, wear, scale, edge, looks, ob.get("seed"), os.environ.get("BAKE_SAMPLES"))).encode())
    digest.update(source.encode())
    key = digest.hexdigest()[:16]
    name = ob.name
    path = os.path.join(ROOT, ".cache", "bakes", f"{name}-{key}.blend")
    if os.path.exists(path):
        with bpy.data.libraries.load(path) as (_, to):
            to.objects = [name]
        bpy.data.objects.remove(ob)
        ob = to.objects[0]
        bpy.context.collection.objects.link(ob)
        ob.name = name
    else:
        weather_bake(ob, size, wear=wear, noise_scale=scale, grime=1.0, wear_width=edge, detail=detail, orm_size=size // 2)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        bpy.data.libraries.write(path, {ob}, compress=False)
    print("BAKED", name, flush=True)
    return ob


def bake(name):
    scale = {"boulder": 2.4, "rock": 4, "stones": 5}.get(name, 1.6 if name.startswith("chunk") else .7)
    ob = PIECES[name](name)
    ob["seed"] = 1 + list(PIECES).index(name)
    ob = baked(ob, SIZE.get(name, 2048), 0, scale, weathering(name))
    ob.data.name = name
    return ob


def far(ob, ratio=.14):
    """A plainer copy with the same picture, for walls nobody gets near."""
    o = bpy.data.objects.new(ob.name + "_far", ob.data.copy())
    bpy.context.collection.objects.link(o)
    mod = o.modifiers.new("thin", "DECIMATE")
    mod.ratio = ratio
    apply_modifiers(o)
    o.data.name = o.name
    return o


if __name__ == "__main__":      # blender -b --python art/kit.py -- foot_a ...    bakes, or: -- sheet
    want = sys.argv[sys.argv.index("--") + 1:]
    reset_done = [bake(n) for n in (PIECES if want == ["sheet"] else want)]
    if want == ["sheet"]:
        x = 0
        for i, ob in enumerate(reset_done):
            wide = max(ob.dimensions.x, .6)
            ob.location = (x + wide / 2, 0, 0)
            x += wide + .5
        studio(floor=True, bg="#9fb6c4", strength=.8)
        key_lights(2.5)
        shot("kit", (x / 2, -17, 3.2), (x / 2, 0, 1.5), 32, (2400, 700))
