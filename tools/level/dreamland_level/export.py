"""From an open level to the file the game reads.

This changes what is open as it goes (copies are made real, volumes get their size, meshes are thinned),
so it only runs in a Blender of its own, which never saves. See build.py."""
import json
import os
import shutil
import struct

import bpy
from mathutils import Matrix, Vector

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
    tmp = os.path.join(parts.ROOT, ".cache", "levels", os.path.basename(path)[:-4] + ".part.glb")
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
