"""Low-polygon models with small compressed textures, for retro mode. Made from the finished models:

    blender -b --python art/retro.py -- third [robot ...]

Few triangles, no normal or roughness maps: the relief is painted into the colour, as it was done
by hand for the GameCube. Textures go through the same 4x4 block compression that machine used
(CMPR, four colours a block), so the blockiness is real. The alpha channel is not see-through: it
says how shiny a spot is, which is where the console's games kept their reflection masks.
"""
import json, os, struct, sys
import bmesh
import bpy
from mathutils import Vector
import numpy as np

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MODELS = os.path.join(HERE, "assets", "models")
# Triangles for the whole model.
BUDGET = {"third": 5200, "second": 6400, "robot": 4200, "flyer": 4400, "ball": 4600, "remote": 300, "stage": 9000, "stage_platform": 1500}
# Scenery is shared by many copies, so each mesh has its own share instead.
SHARE = .16
LARGEST = 512


def pixels(image):
    w, h = image.size
    a = np.empty(w * h * 4, np.float32)
    image.pixels.foreach_get(a)
    return a.reshape(h, w, 4)


def halve(a):
    return (a[0::2, 0::2] + a[1::2, 0::2] + a[0::2, 1::2] + a[1::2, 1::2]) / 4


def cmpr(rgb):
    """Each 4x4 block keeps two 16-bit colours and the two between them."""
    h, w, _ = rgb.shape
    b = rgb.reshape(h // 4, 4, w // 4, 4, 3).swapaxes(1, 2).reshape(-1, 16, 3)
    mean = b.mean(1, keepdims=True)
    d = b - mean
    cov = np.einsum("nki,nkj->nij", d, d) + np.eye(3) * 1e-6
    axis = np.linalg.eigh(cov)[1][:, :, -1]
    t = np.einsum("nki,ni->nk", d, axis)
    ends = [mean[:, 0] + axis * f(t, 1)[:, None] * .94 for f in (np.min, np.max)]
    steps = np.array([31, 63, 31])
    lo, hi = (np.round(np.clip(e, 0, 1) * steps) / steps for e in ends)
    pal = np.stack([lo, hi, (2 * lo + hi) / 3, (lo + 2 * hi) / 3], 1)
    pick = ((b[:, :, None] - pal[:, None]) ** 2).sum(-1).argmin(-1)
    out = np.take_along_axis(pal, pick[:, :, None], 1)
    return out.reshape(h // 4, w // 4, 4, 4, 3).swapaxes(1, 2).reshape(h, w, 3)


def source(socket):
    """The picture behind a socket, and which channel of it."""
    channel = None
    while socket.is_linked:
        link = socket.links[0]
        node = link.from_node
        if node.type == "TEX_IMAGE":
            return node.image, channel
        if node.type == "SEPARATE_COLOR":
            channel = "RGB".index(link.from_socket.name[0])
        inputs = [s for s in node.inputs if s.is_linked and s.name in ("Color", "Image", "A", "B")]
        if not inputs:
            break
        socket = inputs[0]
    return None, None


def repaint(mat):
    if not mat or not mat.use_nodes:
        return
    p = next((n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if not p:
        return
    base, _ = source(p.inputs["Base Color"])
    normal, _ = source(p.inputs["Normal"])
    metal, ch = source(p.inputs["Metallic"])
    for name in ("Normal", "Metallic", "Roughness"):
        for link in list(p.inputs[name].links):
            mat.node_tree.links.remove(link)
    if not base:
        return
    a = pixels(base)[:, :, :3].copy()
    n = a.shape[0]
    if a.shape[0] != a.shape[1] or n & (n - 1) or n < 8:
        return
    if normal and normal.size[0] == n:
        m = pixels(normal)[:, :, :3] * 2 - 1
        shade = np.clip(1 - 1.25 * (1 - m[:, :, 2:]) + .22 * m[:, :, 1:2], .25, 1.25)
        # Draw the relief without making the whole thing darker.
        a *= shade / shade.mean()
    if mat.name.startswith("hair"):
        # Thinning drags corners over the gaps between locks, where the picture is dark.
        lum = a.mean(2)
        usual = np.median(lum[lum > .15])
        k = np.clip((lum / usual - .55) / .25, 0, 1)[..., None]
        a = a * k + np.median(a[lum > usual * .8], 0) * (1 - k)
    shine = np.full((n, n, 1), p.inputs["Metallic"].default_value, np.float32)
    if metal and metal.size[0] == n:
        shine = pixels(metal)[:, :, ch if ch is not None else 2, None].copy()
    a = np.concatenate([a, shine], 2)
    while a.shape[0] > max(LARGEST, 8) or (a.shape[0] > n // 4 and a.shape[0] > 64):
        a = halve(a)
    # Hand-made textures of the time were a little richer than life.
    grey = a[:, :, :3].mean(2, keepdims=True)
    a[:, :, :3] = np.clip(grey + (a[:, :, :3] - grey) * 1.04, 0, 1)
    a[:, :, :3] = cmpr(a[:, :, :3])
    a[:, :, 3] = np.round(np.clip(a[:, :, 3], .02, 1) * 15) / 15
    size = a.shape[0]
    img = bpy.data.images.new(f"{mat.name}_retro", size, size, alpha=True)
    img.alpha_mode = "CHANNEL_PACKED"
    img.pixels.foreach_set(a.astype(np.float32).ravel())
    img.file_format = "PNG"
    img.pack()
    tex = mat.node_tree.nodes.new("ShaderNodeTexImage")
    tex.image = img
    for link in list(p.inputs["Base Color"].links):
        mat.node_tree.links.remove(link)
    mat.node_tree.links.new(tex.outputs["Color"], p.inputs["Base Color"])


def tris(m):
    return sum(len(p.vertices) - 2 for p in m.polygons)


def weld(mesh):
    """The file splits every hard corner, and thinning would tear the surface open there."""
    b = bmesh.new()
    b.from_mesh(mesh)
    bmesh.ops.remove_doubles(b, verts=b.verts, dist=2e-5)
    b.to_mesh(mesh)
    b.free()


# Hairs drawn one by one. A console of the time had no triangles for them.
# Nor could it see his eyes through a lens, so only the frames stay.
TOO_FINE = ("second_strands", "second_lash", "second_brow", "glasses_lens")


def shear():
    """Take single hairs off, down to the shapes they lie on."""
    for mesh in {o.data for o in bpy.data.objects if o.type == "MESH"}:
        gone = {i for i, m in enumerate(mesh.materials) if m and m.name in TOO_FINE}
        if gone:
            b = bmesh.new()
            b.from_mesh(mesh)
            bmesh.ops.delete(b, geom=[f for f in b.faces if f.material_index in gone], context="FACES")
            b.to_mesh(mesh)
            b.free()


def spare_paint(o, mod):
    """Flat ground would lose its paths: nothing in its shape says that they are there. So thin it less
    where the paint changes."""
    tint = o.data.color_attributes["tint"]
    if tint.domain != "POINT":
        return
    c = [Vector(x.color[:3]) for x in tint.data]
    change = [0.0] * len(c)
    for e in o.data.edges:
        a, b = e.vertices
        d = (c[a] / max(sum(c[a]), .01) - c[b] / max(sum(c[b]), .01)).length       # hue, not shade
        change[a], change[b] = max(change[a], d), max(change[b], d)
    most = sorted(change)[int(len(change) * .97)] or 1
    group = o.vertex_groups.new(name="thin")
    for i, d in enumerate(change):
        group.add([i], 1 - min(d / most, 1), "REPLACE")
    mod.vertex_group, mod.vertex_group_factor = group.name, 10


def thin(name, keep=()):
    """Fewer triangles, sharing out what the model may have. `keep`: meshes to leave alone."""
    for mesh in {o.data for o in bpy.data.objects if o.type == "MESH"}:
        if not mesh.shape_keys and mesh not in keep:
            weld(mesh)
    owners = {}
    for o in bpy.data.objects:
        if o.type == "MESH" and len(o.data.polygons) and o.data not in keep:
            owners.setdefault(o.data, []).append(o)
    count = {m: tris(m) for m in owners}
    if name in BUDGET:
        total = sum(c ** .75 for c in count.values())
        want = {m: BUDGET[name] * c ** .75 / total for m, c in count.items()}
        for m in want:        # a face and its hair are looked at the most
            if m.name.startswith(("skin", "hair")):
                want[m] *= 1.8
    else:
        want = {m: c if c < 200 else 200 + (c - 200) * SHARE for m, c in count.items()}
    for mesh, users in owners.items():
        o = users[0]
        ratio = min(1, want[mesh] / count[mesh])
        if o.data.shape_keys:
            o.shape_key_clear()
            weld(o.data)
        if ratio < .98:
            others = users[1:]
            mesh.name += "_full"
            copy = mesh.copy()
            o.data = copy
            mod = o.modifiers.new("thin", "DECIMATE")
            mod.ratio = ratio
            mod.use_collapse_triangulate = True
            if "tint" in copy.color_attributes and ("painted" in copy or copy.name.startswith(("ground", "ledge"))):
                spare_paint(o, mod)
            while o.modifiers[0].name != "thin":
                o.modifiers.move(o.modifiers.find("thin"), 0)
            bpy.context.view_layer.objects.active = o
            with bpy.context.temp_override(object=o, active_object=o):
                bpy.ops.object.modifier_apply(modifier="thin")
            for u in others:
                u.data = o.data
        m = o.data
        # Normals from the new, coarser shape. Only clear corners stay hard.
        if "custom_normal" in m.attributes:
            m.attributes.remove(m.attributes["custom_normal"])
        m.set_sharp_from_angle(angle=1.0)
        for p in m.polygons:
            p.use_smooth = True


def joints(path):
    """Every node's name and resting place, to check the skeleton came through."""
    with open(path, "rb") as f:
        n = struct.unpack("<I", f.read(20)[12:16])[0]
        g = json.loads(f.read(n))
    return {x["name"]: x.get("translation", [0, 0, 0]) + x.get("rotation", [0, 0, 0, 1]) for x in g["nodes"] if "name" in x}


def build(name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    src = os.path.join(MODELS, f"{name}.glb")
    bpy.ops.import_scene.gltf(filepath=src, merge_vertices=True, disable_bone_shape=True)
    before = sum(tris(o.data) for o in bpy.data.objects if o.type == "MESH")
    shear()
    thin(name)
    for mat in bpy.data.materials:
        repaint(mat)
    after = sum(tris(o.data) for o in bpy.data.objects if o.type == "MESH")
    os.makedirs(os.path.join(MODELS, "retro"), exist_ok=True)
    out = os.path.join(MODELS, "retro", f"{name}.glb")
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_animations=False,
                              export_morph=False, export_image_format="AUTO", export_tangents=False,
                              export_vertex_color="NONE",
                              export_all_vertex_colors=False)
    a, b = joints(src), joints(out)
    missing = set(a) - set(b)
    off = max((max(abs(x - y) for x, y in zip(a[k][:3], b[k][:3])) for k in a if k in b), default=0)
    turn = max((1 - abs(sum(x * y for x, y in zip(a[k][3:], b[k][3:]))) for k in a if k in b), default=0)
    assert not missing, f"{name}: lost {missing}"
    assert off < 1e-3 and turn < 1e-3, f"{name}: skeleton moved {off} {turn}"
    print(f"MODEL retro/{name}: {before} -> {after} tris, {os.path.getsize(out) / 1e6:.2f} MB")


if __name__ == "__main__":       # tools/level uses the same steps on whole levels
    for n in sys.argv[sys.argv.index("--") + 1:]:
        build(n)
