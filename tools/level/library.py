"""Makes the pieces you drop into levels, from what the art scripts left in .cache/pieces:
levels/library_walls.blend, library_nature.blend and library_lab.blend. More than one file, because GitHub
takes none over 100 MB. `tools/level/make.sh library` runs this. Each piece is a collection with its
collision inside."""
import json
import math
import os
import sys
import uuid

import bpy
from mathutils import Matrix, Vector

import bl_ext.user_default.dreamland_level as level

ROOT = level.parts.ROOT
put = level.parts.put
PIECES = os.path.join(ROOT, ".cache", "pieces")
part, *flags = sys.argv[sys.argv.index("--") + 1:]
FILES = {"Walls": "walls", "Rocks and rubble": "walls", "Laboratory": "lab"}      # by shelf. The rest is nature
OUT = os.path.join(ROOT, "levels", part + ".blend")
if os.path.exists(OUT) and "--force" not in flags:
    sys.exit(f"{OUT} is there already, and may have been changed by hand. --force makes it again.")

bpy.context.preferences.filepaths.save_version = 0        # no .blend1 beside it
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
scene = bpy.context.scene
bare = lambda n: n.split(".")[0]


def load(file, only=None):
    """{name: object} of what an art script left."""
    with bpy.data.libraries.load(os.path.join(PIECES, file + ".blend")) as (src, to):
        to.objects = [n for n in src.objects if only is None or bare(n) in only]
    out = {}
    for o in to.objects:
        out.setdefault(bare(o.name), o)
    return out


kit, tiles, key = load("kit"), load("tiles"), load("outside", ("key",))["key"]
with bpy.data.libraries.load(os.path.join(PIECES, "lab_room.blend")) as (src, to):
    seen = {}
    for n in src.meshes:
        if bare(n) != "ceiling":
            seen.setdefault(bare(n), n)
    to.meshes = list(seen.values())
bays = {bare(m.name): m for m in to.meshes}
lab = {n: load("lab_" + n) for n in ("machine", "table", "recorder", "door", "work")}

catalogs, drop = {}, []


def catalog(name):
    return catalogs.setdefault(name, str(uuid.uuid5(uuid.NAMESPACE_URL, "dreamland/" + name)))


def piece(name, where, *objects, about=""):
    """A collection with these in it, offered in the asset browser."""
    c = bpy.data.collections.new(name)
    scene.collection.children.link(c)
    for o in objects:
        for x in [o, *o.children_recursive]:
            for u in list(x.users_collection):
                u.objects.unlink(x)
            c.objects.link(x)
    c.asset_mark()
    c.asset_data.catalog_id = catalog(where)
    c.asset_data.description = about
    if "library_" + FILES.get(where if name != "door_steel" else LAB, "nature") != part:
        drop.append(c)
    return c


def of(mesh, name, at=(0, 0, 0), turn=0, scale=(1, 1, 1)):
    o = bpy.data.objects.new(name, mesh)
    o.location, o.rotation_euler, o.scale = at, (0, 0, math.radians(turn)), scale
    return o


def solid(name, lo, hi, **fields):
    o = bpy.data.objects.new(name + "_solid", None)
    o.empty_display_type, o.empty_display_size = "CUBE", 1
    lo, hi = Vector(lo), Vector(hi)
    o.location, o.scale = (lo + hi) / 2, (hi - lo) / 2
    scene.collection.objects.link(o)
    return put(o, "Solid", **fields)


def around(mesh, name, k=1.0, low=0.0, **fields):
    """A box around a mesh, or a bit inside it. It reaches down to the ground."""
    ps = [v.co for v in mesh.vertices]
    lo, hi = (Vector(f(p[i] for p in ps) for i in range(3)) for f in (min, max))
    mid, half = (lo + hi) / 2, (hi - lo) / 2 * k
    a, b = mid - half, mid + half
    a.z, b.z = min(a.z, low), hi.z - (hi.z - lo.z) * (1 - k) * .4
    return solid(name, a, b, **fields)


W, T, H = 3.0, .8, 3.8        # of a panel, see art/kit.py
m = {n: o.data for n, o in kit.items()}
for me in [*m.values(), *bays.values()]:
    me.name = bare(me.name)
WALLS = "Walls"
half = (W / 2, T / 2)
for n, src, about in (("wall_foot", "foot_a", "Stands on the ground"), ("wall_foot_b", "foot_b", "Stands on the ground"),
                      ("wall_high", "high_a", "For higher up"), ("wall_high_b", "high_b", "For higher up")):
    piece(n, WALLS, of(m[src], n + "_mesh"), solid(n, (-half[0], -half[1], 0), (*half, H)), about=f"3 m of wall, 3.8 m high. {about}")
piece("wall_ruin", WALLS, of(m["ruin"], "wall_ruin_mesh"), solid("wall_ruin", (-half[0], -half[1], 0), (*half, 2.6)), about="Its top has come down")
piece("wall_pillar", WALLS, of(m["pillar"], "wall_pillar_mesh"), around(m["pillar"], "wall_pillar"), about="Goes between two panels")
piece("wall_cap", WALLS, of(m["cap"], "wall_cap_mesh"), solid("wall_cap", (-1.52, -.55, 0), (1.52, .55, .28), wall_jump=False), about="Goes on top of a panel")
piece("wall_section", WALLS, of(m["foot_a"], "wall_section_panel"), of(m["pillar"], "wall_section_left", (-1.5, 0, 0)), of(m["pillar"], "wall_section_right", (1.5, 0, 0), 180),
      of(m["cap"], "wall_section_top", (0, 0, H - .02)), solid("wall_section", (-1.73, -.52, 0), (1.73, .52, H + .26)), about="Panel, two pillars and a cap. Put them 3 m apart")

ROCKS = "Rocks and rubble"
for n, k in (("chunk_a", .85), ("chunk_b", .8), ("slab", .85), ("boulder", .8), ("rock", .75)):
    piece(n, ROCKS, of(m[n], n + "_mesh"), around(m[n], n, k, wall_jump=False))
piece("stones", ROCKS, of(m["stones"], "stones_mesh"), about="Small enough to walk over")
piece("crate", "Things", of(m["crate"], "crate_mesh"), solid("crate", (-.6, -.6, 0), (.6, .6, 1.2), wall_jump=False), about="1.2 m a side, one jump high")

PLANTS = "Plants"
for n in ("grass", "fern", "broad", "fallen", "vine", "creeper"):
    piece(n, PLANTS, of(m[n], n + "_mesh"), about={"vine": "Hangs from its origin. The wall is behind it", "creeper": "Hangs from its origin. The wall is behind it"}.get(n, ""))
piece("turf_patch", PLANTS, of(m["turf_patch"], "turf_patch_mesh"), about="3 m of short grass. Left out when Grass is off")
for n, r in (("tree", .2), ("tall", .24)):
    piece(n if n == "tree" else "tree_tall", PLANTS, of(m[n], n + "_mesh"), solid(n, (-r, -r, -.6), (r, r, 3), wall_jump=False, blocks_camera=False, ledge=False))

LAB = "Laboratory"
for n, me in bays.items():
    if n.startswith("bay"):
        piece("lab_" + n, LAB, of(me, "lab_" + n + "_mesh"), solid("lab_" + n, (-.66, 0, 0), (.66, .14, 3.6)), about="1.32 m of wall. The room is on its -Y side")
    else:
        piece("lab_" + n, LAB, of(me, "lab_" + n + "_mesh"), solid("lab_" + n, (-1.5, -1.5, -.2), (1.5, 1.5, 0), wall_jump=False), about="3 m of floor")
t = lab["table"]["table"]
t.name = "lab_table_mesh"
piece("lab_table", LAB, t, solid("lab_table", (-.96, -.43, 0), (.96, .43, .9), wall_jump=False))
r = lab["recorder"]["recorder"]
r.name = "lab_recorder_mesh"
piece("lab_recorder", LAB, r)
body = lab["machine"]["machine"]
body.name = "lab_machine_body"
put(body.children[0], "Door", turn=-105, seconds=1.2)
piece("lab_machine", LAB, body, solid("lab_machine", (-.95, -.95, 0), (.95, .60, 2.8)), about="Its open side looks to +Y")

for n, room, about in (("bench", ((-1.08, -.76, 0), (1.08, 0, .92)), "A workbench, with a board above it"), ("instruments", ((-.62, -.62, 0), (.62, 0, 1.96)), "What watched the machine"),
                         ("rack_a", ((-.76, -.46, 0), (.76, 0, 2.0)), "Shelves of binders and tapes"), ("rack_b", ((-.76, -.46, 0), (.76, 0, 2.0)), "Shelves of jars, leads and cartons"),
                         ("filing", ((-.49, -.62, 0), (.49, 0, 1.33)), "Cabinets, one drawer left out"), ("bottles", ((-.33, -.32, 0), (.33, 0, 1.45)), "Two bottles of gas, on a chain"),
                         ("stool", ((-.2, -.2, 0), (.2, .2, .64)), ""), ("tabletop", None, "A lamp, notes and a cup, for a table: the origin is the middle of its top")):
    o = lab["work"][n]
    o.name = "lab_" + n + "_mesh"
    piece("lab_" + n, LAB, o, *([solid("lab_" + n, *room, wall_jump=False)] if room else []), about=about)

DOORS = "Doors"
frame = lab["door"]["door_frame"]
leaf = frame.children[0]
frame.name = "door_steel_frame"
put(leaf, "Door", turn=100, seconds=.9)
s = solid("door_leaf", (0, -.06, 0), (1.2, .06, 2.36), wall_jump=False)
s.parent = leaf
piece("door_steel", DOORS, frame, solid("door_left", (-.75, -.13, 0), (-.61, .13, 2.56)), solid("door_right", (.61, -.13, 0), (.75, .13, 2.56)),
      solid("door_top", (-.61, -.13, 2.4), (.61, .13, 2.56)), about="With its frame. It opens when you come near. For a key: Unpack piece, then write the event in the leaf's Door")
x, z, y = 1.44, 2.5, .05
wood = tiles["tile_wood"].data.materials[0]


def cube(name, lo, hi, mat):
    me = bpy.data.meshes.new(name)
    a, b = lo, hi
    vs = [(p, q, r_) for p in (a[0], b[0]) for q in (a[1], b[1]) for r_ in (a[2], b[2])]
    me.from_pydata(vs, [], [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)])
    me.materials.append(mat)
    uv = me.uv_layers.new(name="UVMap")
    for p in me.polygons:
        i = max(range(3), key=lambda k_: abs(p.normal[k_]))
        for l in p.loop_indices:
            c = me.vertices[me.loops[l].vertex_index].co
            u, v = [(1, 2), (0, 2), (0, 1)][i]
            uv.data[l].uv = (c[v] / 2, c[u] / 2)            # boards stand upright
    return me


def metal(name, colour, rough, emit=0):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    b = mat.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value, b.inputs["Roughness"].default_value, b.inputs["Metallic"].default_value = (*colour, 1), rough, 0 if emit else .8
    if emit:
        b.inputs["Emission Color"].default_value, b.inputs["Emission Strength"].default_value = (*colour, 1), emit
    return mat


iron, glow, white = metal("iron", (.035, .04, .045), .55), metal("lamp_glow", (1, .58, .25), .3, 9), metal("lamp_white", (.8, .88, 1), .3, 5)
plank = of(cube("door_plank_leaf", (0, -y / 2, .02), (x, y / 2, z), wood), "door_plank_leaf")
scene.collection.objects.link(plank)
for i, h in enumerate((.45, 2.05)):
    b = of(cube(f"door_plank_strap_{i}", (0, -y / 2 - .012, h), (x * .82, y / 2 + .012, h + .09), iron), f"door_plank_strap_{i}")
    scene.collection.objects.link(b)
    b.parent = plank
put(plank, "Door")
s = solid("door_plank", (0, -.06, 0), (x, .06, z), wall_jump=False)
s.parent = plank
piece("door_plank", DOORS, plank, about="1.44 m wide, 2.5 m high. It turns about its left edge")

key.name = "key_mesh"
key.location = (0, 0, 0)
put(key, "Item", event="key")
piece("key", "Things", key, about="Doors that open on the event \"key\" open when it is taken")


def lamp(name, at, lumens, colour, reach):
    d = bpy.data.lights.new(name, "POINT")
    d.energy, d.color, d.use_shadow, d.use_custom_distance, d.cutoff_distance = lumens / 683, colour, False, True, reach
    o = bpy.data.objects.new(name + "_light", d)
    o.location = at
    return o


arm, bulb = cube("wall_lamp_arm", (-.03, -.30, -.02), (.03, 0, .02), iron), cube("wall_lamp_bulb", (-.06, -.36, -.18), (.06, -.24, -.03), glow)
shade = cube("wall_lamp_shade", (-.11, -.41, -.03), (.11, -.19, .03), iron)
piece("wall_lamp", "Lamps", of(arm, "wall_lamp_arm"), of(bulb, "wall_lamp_bulb"), of(shade, "wall_lamp_shade"), lamp("wall_lamp", (0, -.5, -.2), 60_000, (1, .52, .15), 8),
      about="Warm. Its wall is behind it, on +Y")
housing, tube = cube("ceiling_lamp_housing", (-.18, -1.15, -.09), (.18, 1.15, 0), iron), cube("ceiling_lamp_tube", (-.11, -1.05, -.11), (.11, 1.05, -.09), white)
piece("ceiling_lamp", "Lamps", of(housing, "ceiling_lamp_housing"), of(tube, "ceiling_lamp_tube"), lamp("ceiling_lamp", (0, 0, -.4), 85_000, (.7, .85, 1), 11), about="Cold, for indoors")

for c in drop:
    for o in list(c.all_objects):
        bpy.data.objects.remove(o)
    bpy.data.collections.remove(c)
if part != "library_nature":
    for o in tiles.values():
        bpy.data.objects.remove(o)
    tiles = {}

# Surfaces for what you build yourself. Two metres to a picture: keep to that in the UVs.
for n, o in tiles.items():
    mat = o.data.materials[0]
    mat.name = n
    mat.asset_mark()
    mat.asset_data.catalog_id = catalog("Surfaces")
    mat.asset_data.description = "Repeats every 2 m"
if part == "library_nature":
    # The painted ground, for terrain.
    for n in ("ground",):
        if n not in bpy.data.materials:
            with bpy.data.libraries.load(os.path.join(PIECES, "outside.blend")) as (src, to):
                to.materials = [n]
        bpy.data.materials[n].use_fake_user = True
    g = bpy.data.materials["ground"]
    g.asset_mark()
    g.asset_data.catalog_id = catalog("Surfaces")
    g.asset_data.description = "Grass, dirt, fallen leaves and stones, by a colour attribute called mix: red is dirt, green leaves, blue stones"
# Let go of everything the pieces in this file do not use.
for o in [*kit.values(), *tiles.values()]:
    bpy.data.objects.remove(o)
for ids in (bpy.data.meshes, bpy.data.materials):
    for i in ids:
        i.use_fake_user = i.asset_data is not None
bpy.ops.outliner.orphans_purge(do_local_ids=True, do_recursive=True)
for me in bpy.data.meshes:
    me.use_fake_user = True          # the levels ask for some of them by name


# --- pictures for the asset browser ---------------------------------------------
def pictures():
    r = scene.render
    r.engine = "BLENDER_EEVEE"
    r.resolution_x = r.resolution_y = 256
    r.film_transparent = True
    r.image_settings.file_format = "PNG"
    scene.world = bpy.data.worlds.new("studio")
    scene.world.use_nodes = True
    scene.world.node_tree.nodes["Background"].inputs[0].default_value = (.55, .62, .7, 1)
    d = bpy.data.lights.new("studio", "SUN")
    d.energy = 3.2
    sun = bpy.data.objects.new("studio", d)
    sun.rotation_euler = (.8, .2, -.6)
    cam = bpy.data.objects.new("studio_camera", bpy.data.cameras.new("studio"))
    for o in (sun, cam):
        scene.collection.objects.link(o)
    scene.camera = cam
    all_ = [c for c in bpy.data.collections if c.asset_data]
    tmp = os.path.join(ROOT, ".cache", part + ".png")
    r.filepath = tmp
    lights = [o for c in all_ for o in c.all_objects if o.type == "LIGHT"]
    for o in lights:
        o.hide_render = True
    for c in all_:
        for x in all_:
            x.hide_render = x != c
        ps = [level.shape.world(o) @ Vector(b) for o in c.all_objects if o.type == "MESH" for b in o.bound_box]
        lo, hi = (Vector(f(p[i] for p in ps) for i in range(3)) for f in (min, max))
        mid, size = (lo + hi) / 2, max((hi - lo).length, .2)
        side = 1 if c.name in ("lab_machine", "lab_recorder") else -1
        cam.location = mid + Vector((.55, side, .45)).normalized() * size * 1.75
        cam.rotation_euler = (mid - cam.location).to_track_quat("-Z", "Y").to_euler()
        cam.data.lens, cam.data.clip_end = 50, 200
        bpy.ops.render.render(write_still=True)
        img = bpy.data.images.load(tmp, check_existing=False)
        p = c.preview_ensure()
        p.image_size = img.size
        p.image_pixels_float = list(img.pixels)
        bpy.data.images.remove(img)
        if os.environ.get("SHEET"):
            os.replace(tmp, os.path.join(os.environ["SHEET"], c.name + ".png"))
    for x in all_:
        x.hide_render = False
    for o in lights:
        o.hide_render = False
    for o in (sun, cam):
        bpy.data.objects.remove(o)
    for n in (n for n in tiles if n in bpy.data.materials):         # a surface shows itself
        img = next(x.image for x in bpy.data.materials[n].node_tree.nodes if x.type == "TEX_IMAGE" and x.image.name.startswith(n + "_color"))
        small = img.copy()
        small.scale(256, 256)
        p = bpy.data.materials[n].preview_ensure()
        p.image_size, p.image_pixels_float = small.size, list(small.pixels)
        bpy.data.images.remove(small)


pictures()
# All of them stand on the origin, so show one at a time to whoever opens the library itself.
for i, c in enumerate(bpy.context.view_layer.layer_collection.children):
    c.hide_viewport = i > 0
catalog("Surfaces")
with open(os.path.join(os.path.dirname(OUT), "blender_assets.cats.txt"), "w") as f:
    f.write("# Made by tools/level/library.py: the shelves of the asset browser.\nVERSION 1\n\n")
    f.writelines(f"{i}:{n}:{n.replace(' ', '-')}\n" for n, i in sorted(catalogs.items()))
bpy.ops.file.pack_all()
bpy.ops.wm.save_as_mainfile(filepath=OUT, compress=True)
print(f"LEVEL {part}: {sum(c.asset_data is not None for c in bpy.data.collections)} pieces, {os.path.getsize(OUT) / 1e6:.1f} MB")
