"""From an open level to the two files the game reads: the finished look and the retro one.

This changes what is open as it goes (copies are made real, volumes get their size, meshes are thinned),
so it only runs in a Blender of its own, which never saves. See build.py."""
import json
import os
import shutil
import struct
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector, noise

from . import parts, shape


class LightNotes:
    """What glTF has no word for: whether a lamp throws shadows, and how far it reaches."""

    def gather_node_hook(self, node, ob, settings):
        if ob is not None and getattr(ob, "type", None) == "LIGHT":
            node.extras = (node.extras or {}) | {"shadow": ob.data.use_shadow}
            if ob.data.use_custom_distance:
                node.extras["range"] = round(ob.data.cutoff_distance, 4)


def unpack(scene):
    """Every collection instance becomes real objects, that share their meshes with it."""
    for _ in range(8):
        found = [o for o in scene.objects if o.instance_type == "COLLECTION" and o.instance_collection]
        if not found:
            return
        for inst in found:
            c = inst.instance_collection
            inst.instance_type = "NONE"
            copies = {o: o.copy() for o in c.all_objects}
            for o, n in copies.items():
                inst.users_collection[0].objects.link(n)
                if o.parent in copies:
                    n.parent = copies[o.parent]
                else:
                    n.parent, n.matrix_parent_inverse = inst, Matrix()
                    n.matrix_basis = Matrix.Translation(-c.instance_offset) @ shape.world(o)
    raise RuntimeError("collections are nested more than 8 deep, or inside themselves")


def prepare(scene):
    unpack(scene)
    kept = set(scene.objects)
    for o in [o for o in bpy.data.objects if o not in kept]:
        bpy.data.objects.remove(o)
    # More than once: what something borrowed points to only comes over after it has itself.
    for _ in range(8):
        borrowed = [i for ids in (bpy.data.objects, bpy.data.meshes, bpy.data.materials, bpy.data.images, bpy.data.node_groups, bpy.data.lights)
                    for i in ids if i.library]
        if not borrowed:
            break
        for i in borrowed:
            i.make_local()
        bpy.data.orphans_purge(do_local_ids=False, do_linked_ids=True, do_recursive=True)
    for owner in (scene, *scene.objects):
        parts.complete(owner)
    dg = bpy.context.evaluated_depsgraph_get()
    for ob in list(scene.objects):
        # Curves, text and modifiers become plain meshes. Without any, meshes stay shared.
        shaped = ob.type == "MESH" and any(m.show_viewport for m in ob.modifiers)
        if (shaped or ob.type in ("CURVE", "FONT", "SURFACE", "META")) and not ob.hide_render:
            me = bpy.data.meshes.new_from_object(ob.evaluated_get(dg), preserve_all_data_layers=True, depsgraph=dg)
            if ob.type == "MESH":
                ob.modifiers.clear()
                ob.data = me
            else:
                n = bpy.data.objects.new(ob.name + "_mesh", me)
                ob.users_collection[0].objects.link(n)
                n.matrix_world = ob.matrix_world
                ob.hide_render = True
        has = parts.names(ob)
        if not any(p in shape.VOLUMES for p in has):
            continue
        if ob.type == "EMPTY":
            # The size it is drawn at is lost in the file, so make it part of the scale.
            size = ob.empty_display_size
            for c in ob.children:
                c.matrix_parent_inverse = Matrix.Diagonal((1 / size,) * 3).to_4x4() @ c.matrix_parent_inverse
            ob.scale = Vector(ob.scale) * size
            ob.empty_display_size = 1
        elif "Hidden" not in has and ob.display_type in ("WIRE", "BOUNDS"):
            parts.put(ob, "Hidden")
    bpy.context.view_layer.update()


def write(path, images):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    # Made outside assets/ and moved in when finished. The running game reloads a file that arrives, but
    # not one that only changes its name in there, and it should never see half a file.
    look = ".retro" if os.path.basename(os.path.dirname(path)) == "retro" else ""
    tmp = os.path.join(parts.ROOT, ".cache", "levels", os.path.basename(path)[:-4] + look + ".part.glb")
    os.makedirs(os.path.dirname(tmp), exist_ok=True)
    bpy.context.scene.skein_extension_properties.extras = True
    bpy.ops.export_scene.gltf(
        filepath=tmp, export_format="GLB", export_yup=True, export_apply=False, export_animations=False, export_morph=False,
        export_tangents=False, export_image_format=images, export_image_quality=88, export_vertex_color="ACTIVE",
        export_all_vertex_colors=False, export_lights=True, export_cameras=False, export_import_convert_lighting_mode="SPEC",
        use_renderable=True, use_active_scene=True, export_extras=False)
    info = number(tmp)
    shutil.move(tmp, path)        # a plain rename, unless LEVEL_OUT is on another disk
    return info


def number(path):
    """Give every node with parts its own number, since copies share a name with what they are copies of."""
    with open(path, "rb") as f:
        head = f.read(20)
        size = struct.unpack("<I", head[12:16])[0]
        g, rest = json.loads(f.read(size)), f.read()
    n = 0
    for i, node in enumerate(g["nodes"]):
        if "skein" in node.get("extras", {}):
            node["extras"]["id"] = i
            n += 1
    text = json.dumps(g, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    with open(path, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 20 + len(text) + len(rest)) + struct.pack("<I4s", len(text), b"JSON") + text + rest)
    return n, len(g["nodes"]), os.path.getsize(path) / 1e6


TILE = 3.2          # metres to one picture of the ground, as in art/nature.py


def tile():
    """The ground as one picture that repeats, out of the library, with most of its colour taken out:
    grass and path are the same picture, and the paint says which is which."""
    have = bpy.data.materials.get("ground_tile_even")
    if have:
        return have
    old = bpy.data.materials.get("ground_tile")
    folder = os.path.join(parts.ROOT, "levels")
    for f in sorted(os.listdir(folder)):
        if old is None and f.startswith("library_") and f.endswith(".blend"):
            with bpy.data.libraries.load(os.path.join(folder, f)) as (src, to):
                if "ground_tile" in src.materials:
                    to.materials = ["ground_tile"]
            old = to.materials[0] if to.materials else None
    if old is None:
        raise RuntimeError("the library has no ground_tile")
    m = old.copy()
    m.name = "ground_tile_even"
    node = m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].links[0].from_node
    im = node.image
    px = np.empty(len(im.pixels), np.float32)
    im.pixels.foreach_get(px)
    rgb = px.reshape(-1, 4)[:, :3]
    grey = rgb.mean(1, keepdims=True)
    rgb[:] = np.clip(.5 * (.7 * grey / grey.mean() + .3 * rgb / rgb.mean(0)), 0, 1)
    new = bpy.data.images.new("ground_tile_even", *im.size)
    new.pixels.foreach_set(px)
    new.pack()
    node.image = new
    return m


BRIGHT = 3.0   # a file cannot hold a tint above 1, so the game multiplies by this again (place.rs)


def tinted(ob):
    """Painted ground for retro mode: one picture, with the paint as a tint."""
    me = ob.data.copy()
    me.name = ob.data.name + "_plain"
    me["painted"] = 1
    mix = me.color_attributes.get("mix")
    n = len(me.vertices)
    paint = [(0, 0, 0)] * n
    if mix is not None and mix.domain == "POINT":
        paint = [tuple(c.color)[:3] for c in mix.data]
    elif mix is not None:
        for loop, c in zip(me.loops, mix.data):
            paint[loop.vertex_index] = tuple(c.color)[:3]
    old = me.color_attributes.get("tint")
    if old is not None:
        me.color_attributes.remove(old)
    layer = me.color_attributes.new("tint", "FLOAT_COLOR", "POINT")
    world = [ob.matrix_world @ v.co for v in me.vertices]
    for i, (dirt, leaves, stone) in enumerate(paint):
        # A path has an edge, as it has in the other look.
        dirt = min(max((dirt - .28) / .34, 0), 1)
        dirt *= dirt * (3 - 2 * dirt)
        c = Vector((.85, 1.04, .24)).lerp(Vector((1.76, 1.14, .5)), dirt).lerp(Vector((1.04, .56, .24)), leaves).lerp(Vector((1.42, 1.38, 1.2)), stone)
        p = world[i]
        layer.data[i].color = (*(c * (.86 + .28 * noise.noise(Vector((p.x / 4.3, p.y / 4.3, 8.5)))) / BRIGHT), 1)
    me.color_attributes.active_color = layer
    me.color_attributes.render_color_index = me.color_attributes.find("tint")
    uv = me.uv_layers.active or me.uv_layers.new(name="UVMap")
    for loop, at in zip(me.loops, uv.data):
        p = world[loop.vertex_index]
        at.uv = (p.x / TILE, p.y / TILE)
    me.materials.clear()
    me.materials.append(tile())
    return me


def retro(scene):
    """The same level as a GameCube would have had it. See art/retro.py."""
    sys.path.insert(0, os.path.join(parts.ROOT, "art"))
    import retro as r
    fixed = set()
    for ob in list(scene.objects):
        if ob.type == "MESH":
            if any(m and m.name.split(".")[0] == "ground" for m in ob.data.materials):
                ob.data = tinted(ob)
            elif "plain" in ob.data:       # thinning the finished one would ruin it
                if not isinstance(ob.data["plain"], bpy.types.Mesh):
                    bpy.data.objects.remove(ob)        # 0: too fine a thing for that time, like turf
                    continue
                ob.data = ob.data["plain"]
            if "Solid" in parts.names(ob):
                fixed.add(ob.data)         # what you bump into stays the same
    r.shear()
    r.thin("level", keep=fixed)
    for mat in {s.material for o in scene.objects if o.type == "MESH" for s in o.material_slots if s.material}:
        r.repaint(mat)
