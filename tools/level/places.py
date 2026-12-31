"""Puts the story's first two places together as levels, from the pieces the art scripts left and the numbers
the game had for them before there were level files. `tools/level/make.sh lab outside`.

Afterwards they are ordinary levels: change them in Blender. Meshes and pictures stay in the library, so a
better wall there is a better wall here."""
import json
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector

import bl_ext.user_default.dreamland_level as level

ROOT = level.parts.ROOT
put = level.parts.put
which, *flags = sys.argv[sys.argv.index("--") + 1:]
OUT = os.environ.get("LEVEL_FILE") or os.path.join(ROOT, "levels", which + ".blend")
if os.path.exists(OUT) and "--force" not in flags:
    sys.exit(f"{OUT} is there already, and may have been changed by hand. --force makes it again.")
PIECES = os.path.join(ROOT, ".cache", "pieces")
bpy.context.preferences.filepaths.save_version = 0        # no .blend1 beside it
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
scene = bpy.context.scene
bare = lambda n: n.split(".")[0]
yup = lambda x, y, z: Vector((x, -z, y))        # from the game's axes
WATTS = 1 / 683                                  # Blender's for a lumen or a lux, as glTF counts them


def group(name):
    c = bpy.data.collections.get(name) or bpy.data.collections.new(name)
    if name not in scene.collection.children:
        scene.collection.children.link(c)
    return c


# --- from the library -------------------------------------------------------------
shared = {"meshes": {}, "materials": {}}
for n in ("walls", "nature", "lab"):
    with bpy.data.libraries.load(os.path.join(ROOT, "levels", f"library_{n}.blend"), link=True) as (src, to):
        to.meshes = [m for m in src.meshes if m not in shared["meshes"]]
        to.materials = [m for m in src.materials if m not in shared["materials"]]
    for kind in shared:
        shared[kind].update({bare(i.name): i for i in getattr(to, kind) if i})


def bring(file, only=None):
    """Objects an art script left, with whatever the library has too taken from there instead."""
    with bpy.data.libraries.load(os.path.join(PIECES, file + ".blend")) as (src, to):
        to.objects = [n for n in src.objects if only is None or bare(n) in only]
        to.texts = list(src.texts)
    for o in to.objects:
        same = shared["meshes"].get(bare(o.data.name)) if o.type == "MESH" else None
        if same and len(same.vertices) == len(o.data.vertices):
            o.data = same
    for o in to.objects:
        if o.type == "MESH" and not o.data.library:
            for i, m in enumerate(o.data.materials):
                if m and not m.library and bare(m.name) in shared["materials"]:
                    o.data.materials[i] = shared["materials"][bare(m.name)]
    notes = json.loads(to.texts[0].as_string())
    bpy.data.texts.remove(to.texts[0])
    return to.objects, notes


def place(objects, where, matrix=Matrix()):
    c = group(where)
    for o in objects:
        c.objects.link(o)
        if o.parent is None:
            o.matrix_basis = matrix @ o.matrix_basis


def at(x, y, z, turn=0.0):
    return Matrix.Translation(yup(x, y, z)) @ Matrix.Rotation(turn, 4, "Z")


# --- what the game knows ------------------------------------------------------------
def solid(i, lo, hi, parent=None):
    a, b = yup(*lo), yup(*hi)
    o = bpy.data.objects.new(f"solid_{i}", None)
    o.empty_display_type, o.empty_display_size = "CUBE", 1
    m = Matrix.LocRotScale((a + b) / 2, None, [abs(k) / 2 for k in b - a])
    if parent:
        o.parent, o.matrix_parent_inverse = parent, level.shape.world(parent).inverted()
    o.matrix_basis = m
    group("Collision").objects.link(o)
    return put(o, "Solid")


def spot(name, p, turn=0.0):
    o = bpy.data.objects.new(name, None)
    o.empty_display_size = .3
    o.matrix_basis = at(*p, turn)
    group("Spots").objects.link(o)
    return put(o, "Spot")


def light(name, kind, p, amount, srgb, reach=None, shadow=False, toward=None):
    d = bpy.data.lights.new(name, kind)
    d.energy, d.use_shadow = amount * WATTS, shadow
    d.color = [c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4 for c in srgb]
    if reach:
        d.use_custom_distance, d.cutoff_distance = True, reach
    o = bpy.data.objects.new(name, d)
    o.location = yup(*p)
    if toward is not None:
        o.rotation_euler = (yup(*toward) - o.location).to_track_quat("-Z", "Y").to_euler()
    group("Lights").objects.link(o)
    return o


def view():
    """What a pair of eyes used to a dark room makes of the way out: haze, leaves either side, a path."""
    w, h = 384, 320
    v, u = np.mgrid[0:h, 0:w] / np.array([h, w]).reshape(2, 1, 1)
    rnd = np.random.default_rng(4)
    up = np.clip((v - .30) / .7, 0, 1)[..., None]
    a = np.array([.86, .90, .84]) * (1 - up) + np.array([.62, .80, 1.0]) * up
    side = np.abs(u - .5) * 2
    for k in range(7):                       # leaves, the nearer the darker
        edge = .34 + .07 * k + sum(rnd.uniform(.02, .06) * np.sin(v * f + rnd.uniform(0, 6)) for f in (9, 17, 31, 53))
        top = .92 - .05 * k + .05 * np.sin(u * 23 + k)
        m = (np.clip((side - edge) / .06, 0, 1) * np.clip((top - v) / .08, 0, 1))[..., None]
        tone = np.array([.60, .72, .50]) * (1 - k * .10) * rnd.uniform(.9, 1.1)
        a = a * (1 - m) + tone * m
    m = np.clip((.31 - v + .02 * np.sin(u * 11)) / .05, 0, 1)[..., None]
    path = np.clip(1 - (side - .10 - (.31 - v) * 1.1) / .12, 0, 1)[..., None]
    a = a * (1 - m) + (np.array([.42, .55, .28]) * (1 - path) + np.array([.86, .80, .66]) * path) * m
    for _ in range(3):                       # out of focus
        for ax in (0, 1):
            a = sum(np.roll(a, i, ax) for i in range(-4, 5)) / 9
    glare = np.exp(-(((u - .5) / .30) ** 2 + ((v - .55) / .38) ** 2))[..., None]
    a = np.clip(a + glare * .30, 0, 1)
    img = bpy.data.images.new("daylight", w, h)
    img.pixels.foreach_set(np.concatenate([a, np.ones((h, w, 1))], 2).astype("f").ravel())
    img.pack()
    return img


def lab():
    rooms, _ = bring("lab_room")
    place(rooms, "Room")
    for o in rooms:
        o.name = "lab_" + bare(o.name)
    machine, _ = bring("lab_machine")
    body = next(o for o in machine if o.parent is None)
    place([body, *body.children], "Things", at(3.6, 0, -1.6, .75 * math.pi))
    body.name = "machine_body"
    body.children[0].name = "machine_door"
    put(body.children[0], "Door", turn=-105, seconds=1.2, opens_on="machine")
    for file, name, m in (("lab_table", "table_body", at(-.6, 0, -.9)), ("lab_recorder", "recorder_body", at(-.75, .9, -.9, -.26))):
        (o,), _ = bring(file)
        place([o], "Things", m)
        o.name = name
    # What was worked with here. Backs to the walls, and the way from the machine to the door left free.
    work = {bare(o.name): o for o in bring("lab_work")[0]}
    n, s, e = 0, math.pi, -math.pi / 2
    walls = {"bench": (.55, 0, -4.36, n), "rack_a": (-3.0, 0, -4.36, n), "filing": (-4.75, 0, -4.36, n), "instruments": (5.86, 0, .75, e), "bottles": (5.86, 0, -3.3, e), "rack_b": (2.7, 0, 4.36, s)}
    for name, m in [*((k, at(*v)) for k, v in walls.items()), ("stool", at(-.75, 0, -1.85, .4)), ("tabletop", at(-.6, .9, -.9))]:
        place([work[name]], "Things", m)
        work[name].name = "lab_" + name
    door, _ = bring("lab_door")
    frame = next(o for o in door if o.parent is None)
    place(door, "Things", at(-6.02, 0, 0, math.pi / 2))
    leaf = frame.children[0]
    frame.name, leaf.name = "door_frame", "door_leaf"
    put(leaf, "Door", turn=100, seconds=.9, opens_on="lab")
    for i, (x0, y0, z0, x1, y1, z1) in enumerate((
            (-9.0, -1.0, -5.0, 7.0, 0.0, 5.0), (-7.0, 0.0, -5.5, 7.0, 4.0, -4.42), (-7.0, 0.0, 4.42, 7.0, 4.0, 5.5), (5.92, 0.0, -5.0, 7.0, 4.0, 5.0),
            (-9.0, 0.0, -5.0, -5.92, 4.0, -0.62), (-9.0, 0.0, 0.62, -5.92, 4.0, 5.0), (-1.56, 0.0, -1.33, 0.36, 0.9, -0.47), (2.75, 0.0, -2.45, 4.45, 3.0, -0.75),
            (-9.0, 3.6, -5.5, 7.0, 4.6, 5.5),
            (-.53, 0, -5.0, 1.63, .92, -3.6), (-3.76, 0, -5.0, -2.24, 2.0, -3.9), (-5.24, 0, -5.0, -4.26, 1.33, -3.74), (5.24, 0, .13, 6.5, 1.96, 1.37),
            (5.54, 0, -3.63, 6.5, 1.45, -2.97), (1.94, 0, 3.9, 3.46, 2.0, 5.0), (-.92, 0, -2.02, -.58, .64, -1.68))):
        solid(i, (x0, y0, z0), (x1, y1, z1))
    bpy.context.view_layer.update()
    solid("door", (-9.0, 0.0, -0.62), (-5.92, 4.0, 0.62), leaf)
    spot("recorder", (-.75, .9, -.9))
    spot("machine", (3.6, .24, -1.6), math.radians(135))
    spot("top", (1.5, 0, .5))
    spot("start", (1.5, 0, 1.0), math.pi / 2)
    spot("exit", (-6.6, 0, 0), math.pi / 2)
    n = 0
    for x in (-3.6, 0.0, 3.6):
        for z in (-2.2, 2.2):
            if (x, z) not in ((-3.6, -2.2), (3.6, 2.2)):        # `DEAD` in lab.py
                light(f"ceiling_light_{n}", "POINT", (x, 3.1, z), 95_000, (.93, .97, 1), 11, x == 0)
            n += 1
    light("machine_light", "POINT", (3.6, 2.2, -1.6), 60_000, (.4, .65, 1), 5)
    light("table_lamp", "POINT", (-.33, 1.33, -1.0), 21_000, (1, .74, .44), 4.5)
    light("scope_light", "POINT", (-.1, 1.25, -3.75), 2_500, (.45, 1, .75), 2)
    # Daylight past the door.
    m = bpy.data.materials.new("daylight")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (0, 0, 0, 1)
    b.inputs["Emission Strength"].default_value = 9.0
    tex = m.node_tree.nodes.new("ShaderNodeTexImage")
    tex.image = view()
    m.node_tree.links.new(tex.outputs["Color"], b.inputs["Emission Color"])
    me = bpy.data.meshes.new("daylight")
    # Bent round the doorway, since the room sees it from the side, with a floor to step out on.
    n, around = 24, []
    for i in range(n + 1):
        a = math.pi * i / n
        around.append((-6.16 - 2.5 * math.sin(a), -2.5 * math.cos(a)))
    points = [(x, y, z) for z in (-.02, 4.2) for x, y in around]
    me.from_pydata(points, [], [(i, i + 1, n + 2 + i, n + 1 + i) for i in range(n)] + [tuple(range(n + 1))])
    uv = me.uv_layers.new(name="UVMap")
    for f in me.polygons:
        for k in f.loop_indices:
            v = me.loops[k].vertex_index
            uv.data[k].uv = (.5, .06) if f.index == n else (.8 - .6 * (v % (n + 1)) / n, .12 + .86 * (v > n))
    me.materials.append(m)
    group("Lights").objects.link(bpy.data.objects.new("daylight", me))
    put(scene, "Air", sky="Plain", backdrop=(.01, .012, .018), ambient=(.7, .8, 1.0), ambient_brightness=170.0, reflections=0.0, fog=0.0, music="lab")


def outside():
    objects, notes = bring("outside")
    kinds = {"Ground": ("ground_", "ledge"), "Turf": ("turf",), "Plants": ("fern", "broad", "tree", "tall", "grass", "vine", "creeper", "fallen"),
             "Rubble": ("chunk", "slab", "stones", "rock", "boulder"), "Built": ("crates", "gate", "nails", "house")}
    for o in objects:
        n = bare(o.name)
        where = next((k for k, v in kinds.items() if n.startswith(v)), "Things" if n == "key" else "Walls")
        o.name = f"{n}_{len(o.name) and o.name.rsplit('_', 1)[-1]}" if "." in o.name and "_" in o.name.split(".")[-1] else o.name
        place([o], where)
        if o.data.name.startswith(("ground_low", "ground_high")):
            put(o, "Ground")
        elif n == "key":
            key = o
    put(put(key, "Spot"), "Item", event="key")
    # The key is there to teach the second jump, so the crate it lies on cannot be hung from.
    # Nor can the walls around it all, which are solid higher up than they look.
    kx, kh, kz = next(p[:3] for n, *p in notes["spots"] if n == "key")
    under = [i for i, s in enumerate(notes["solids"]) if s[0] < kx < s[3] and s[2] < kz < s[5] and s[4] <= kh + .1]
    crate = max(under, key=lambda i: notes["solids"][i][4])
    for i, s in enumerate(notes["solids"]):
        put(solid(i, s[:3], s[3:]), "Solid", ledge=i != crate and s[4] < 7)
    spots = {n: p for n, *p in notes["spots"]}
    for n, p in spots.items():
        if n != "key":
            spot(n, p)
        else:
            assert (key.location - yup(*p)).length < 1e-4
    for n in ("lab_door", "house_door"):
        door, _ = bring("lab_door")
        frame = next(o for o in door if o.parent is None)
        place(door, "Things", at(*spots[n]))
        frame.name, leaf = n + "_frame", frame.children[0]
        leaf.name = n + "_leaf"
        if n == "house_door":
            put(leaf, "Door", turn=100, seconds=.9, opens_on="house")
    h = Vector(spots["house_door"])
    light("house_lamp", "POINT", h + Vector((1.15, 2.0, .5)), 45_000, (1, .72, .42), 9)
    light("room_lamp", "POINT", h + Vector((.6, 2.0, -3.6)), 32_000, (1, .74, .46), 4.2)
    light("porch_lamp", "POINT", h + Vector((-.6, 2.2, -2.2)), 60_000, (1, .76, .5), 7)
    light("sun", "SUN", (9, 14, 11), 19_500, (1, .91, .76), shadow=True, toward=(0, 0, 0))
    put(scene, "Air", sky="Day", ambient_brightness=600.0, fog=170.0)
    heights(notes["fields"])


def heights(fields):
    """The ground you see must be the ground the game stood on before."""
    dg = bpy.context.evaluated_depsgraph_get()
    worst = 0
    for (x0, z0, step, nx, nz, hs), name in zip(fields, ("ground_low", "ground_high")):
        o = next(o for o in scene.objects if o.name.startswith(name)).evaluated_get(dg)
        for j in range(nz):
            for i in range(nx):
                p = Vector((x0 + i * step, -(z0 + j * step), 50))
                p.x, p.y = min(max(p.x, x0 + 1e-3), x0 + (nx - 1) * step - 1e-3), min(max(p.y, -z0 - (nz - 1) * step + 1e-3), -z0 - 1e-3)
                hit, q, *_ = o.ray_cast(p, (0, 0, -1))
                assert hit, f"no ground at {p}"
                worst = max(worst, abs(q.z - hs[j * nx + i]))
    print(f"LEVEL {which}: the ground is within {worst * 1000:.1f} mm of the old height maps")


{"lab": lab, "outside": outside}[which]()
for ob, what in level.check.check(scene):
    print(f"LEVEL {which}: {ob.name + ': ' if ob else ''}{what}")
bpy.ops.outliner.orphans_purge(do_local_ids=True, do_recursive=True)
bpy.ops.file.pack_all()
bpy.ops.wm.save_as_mainfile(filepath=OUT, compress=True)
bpy.ops.file.make_paths_relative()
bpy.ops.wm.save_mainfile(compress=True)
print(f"LEVEL {which}: {len(scene.objects)} objects, {os.path.getsize(OUT) / 1e6:.1f} MB, from {[l.filepath for l in bpy.data.libraries]}")
