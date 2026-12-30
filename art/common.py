"""Shared helpers for the model scripts. Units are metres, +Y is forward, Z is up."""
import json
import math
import os
import sys
from types import SimpleNamespace

import bmesh
import bpy
from mathutils import Matrix, Vector

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MODELS = os.path.join(ROOT, "assets", "models")
PREVIEWS = os.path.join(ROOT, "art", "previews")


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def srgb(hex_color):
    h = hex_color.lstrip("#")
    c = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c)


def material(name, color, rough=0.6, metal=0.0, emit=0.0, alpha=1.0):
    m = bpy.data.materials.get(name)
    if m:
        return m
    m = bpy.data.materials.new(name)
    m.use_fake_user = True  # MPFB purges unused materials
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    rgb = (*srgb(color), 1)
    b.inputs["Base Color"].default_value = rgb
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    if emit:
        b.inputs["Emission Color"].default_value = rgb
        b.inputs["Emission Strength"].default_value = emit
    if alpha < 1:
        b.inputs["Alpha"].default_value = alpha
        m.surface_render_method = "BLENDED"
    m.use_backface_culling = alpha == 1
    return m


def activate(ob):
    bpy.ops.object.select_all(action="DESELECT")
    ob.select_set(True)
    bpy.context.view_layer.objects.active = ob


def apply_modifiers(ob):
    activate(ob)
    for mod in list(ob.modifiers):
        bpy.ops.object.modifier_apply(modifier=mod.name)


def _finish(bm, name, mat, bevel=0.0, segments=2, bone=None, angle=35, recalc=True):
    bm.normal_update()
    if recalc:
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    me.materials.append(mat)
    if bevel:
        mod = ob.modifiers.new("bevel", "BEVEL")
        mod.width = bevel
        mod.segments = segments
        mod.limit_method = "ANGLE"
        mod.angle_limit = math.radians(angle)
        mod.harden_normals = False
        apply_modifiers(ob)
    activate(ob)
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(angle))
    if bone:
        g = ob.vertex_groups.new(name=bone)
        g.add(range(len(ob.data.vertices)), 1.0, "REPLACE")
    return ob


def box(name, size, loc, mat, bevel=0.01, rot=None, bone=None, taper=1.0):
    """Box centred on loc. taper scales the top face."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1)
    for v in bm.verts:
        k = taper if v.co.z > 0 else 1
        v.co = Vector((v.co.x * size[0] * k, v.co.y * size[1] * k, v.co.z * size[2]))
    m = Matrix.Translation(loc)
    if rot is not None:
        m = m @ (rot.to_4x4() if hasattr(rot, "to_4x4") else rot)
    bm.transform(m)
    return _finish(bm, name, mat, bevel, bone=bone)


def rod(name, a, b, r, mat, r2=None, segs=20, bevel=0.0, bone=None):
    """Cylinder or cone from a to b."""
    a, b = Vector(a), Vector(b)
    d = b - a
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=segs, radius1=r,
                          radius2=r if r2 is None else r2, depth=d.length)
    bm.transform(Matrix.Translation((a + b) / 2) @ d.to_track_quat("Z", "Y").to_matrix().to_4x4())
    return _finish(bm, name, mat, bevel, bone=bone)


def ball(name, loc, r, mat, scale=(1, 1, 1), bone=None):
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=24, v_segments=14, radius=r)
    bm.transform(Matrix.Translation(loc) @ Matrix.Diagonal((*scale, 1)))
    return _finish(bm, name, mat, bone=bone, angle=80)


def lathe(name, profile, mat, loc=(0, 0, 0), segs=48, arc=(0, 360), scale=(1, 1), bone=None,
          angle=35, bevel=0.0):
    """Spin a list of (radius, z) around Z. A closed profile (first == last) makes a solid shell."""
    bm = bmesh.new()
    full = arc[1] - arc[0] >= 360
    n = segs if full else segs + 1
    rings = []
    for i in range(n):
        t = math.radians(arc[0] + (arc[1] - arc[0]) * i / segs)
        rings.append([bm.verts.new((r * math.cos(t) * scale[0], r * math.sin(t) * scale[1], z))
                      for r, z in profile])
    for i in range(segs):
        A, B = rings[i], rings[(i + 1) % n]
        for j in range(len(profile) - 1):
            bm.faces.new((A[j], B[j], B[j + 1], A[j + 1]))
    if not full:
        for ring in (rings[0], rings[-1]):
            if len(ring) > 2:
                bm.faces.new(ring)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bm.transform(Matrix.Translation(loc))
    return _finish(bm, name, mat, bevel, bone=bone, angle=angle)


def plate(name, outline, thickness, mat, matrix, bevel=0.004, bone=None):
    """Extrude a 2D outline (local XY) by thickness (local Z, centred), then place it."""
    bm = bmesh.new()
    vs = [bm.verts.new((x, y, -thickness / 2)) for x, y in outline]
    f = bm.faces.new(vs)
    r = bmesh.ops.extrude_face_region(bm, geom=[f])
    bmesh.ops.translate(bm, vec=(0, 0, thickness),
                        verts=[g for g in r["geom"] if isinstance(g, bmesh.types.BMVert)])
    bm.transform(matrix)
    return _finish(bm, name, mat, bevel, bone=bone)


def cable(name, points, r, mat, bone=None, sides=3, steps=8):
    cu = bpy.data.curves.new(name, "CURVE")
    cu.dimensions = "3D"
    cu.bevel_depth = r
    cu.bevel_resolution = sides
    cu.resolution_u = steps
    sp = cu.splines.new("BEZIER")
    sp.bezier_points.add(len(points) - 1)
    for p, co in zip(sp.bezier_points, points):
        p.co = co
        p.handle_left_type = p.handle_right_type = "AUTO"
    tmp = bpy.data.objects.new(name, cu)
    bpy.context.collection.objects.link(tmp)
    activate(tmp)
    bpy.ops.object.convert(target="MESH")
    ob = bpy.context.object
    ob.data.materials.clear()
    ob.data.materials.append(mat)
    if bone:
        ob.vertex_groups.new(name=bone).add(range(len(ob.data.vertices)), 1.0, "REPLACE")
    return ob


def smooth_profile(points, per=6):
    """Catmull-Rom through (r, z) points, for round shells without facets."""
    P = [Vector((*p, 0)) for p in points]
    P = [P[0] * 2 - P[1]] + P + [P[-1] * 2 - P[-2]]
    out = []
    for i in range(1, len(P) - 2):
        a, b, c, d = P[i - 1:i + 3]
        for k in range(per):
            t = k / per
            v = 0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t
                       + (3 * b - a - 3 * c + d) * t ** 3)
            out.append((max(v.x, 0), v.y))
    out.append(tuple(points[-1]))
    return out


def weather_bake(ob, size=2048, wear=1.0, grime=1.0, wear_width=0.006, noise_scale=7.0, detail=None, orm_size=None):
    """Turn flat colours into worn paint and bake the result to one texture set.

    Edges of painted parts chip to bare metal, creases and low areas collect dirt.
    Emissive and transparent materials are left alone.

    detail(material, nodes) adds fine surface shape and also bakes a normal map with softened
    edges. orm_size bakes the roughness and metal map smaller than the rest.
    It returns None or a dict: "height" (a socket, in metres) and "color" (tone -> socket).
    """
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "CUDA"):
        try:
            prefs.compute_device_type = kind
            prefs.get_devices()
            for d in prefs.devices:
                d.use = d.type == kind
            sc.cycles.device = "GPU"
            break
        except TypeError:
            continue
    sc.cycles.samples = int(os.environ.get("BAKE_SAMPLES", 10))   # lower it, or raise BAKE_SHRINK, for quick drafts
    shrink = int(os.environ.get("BAKE_SHRINK", 1))
    size, orm_size = size // shrink, orm_size and orm_size // shrink
    activate(ob)
    me = ob.data
    while me.uv_layers:
        me.uv_layers.remove(me.uv_layers[0])
    me.uv_layers.new(name="UVMap")
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.002)
    bpy.ops.object.mode_set(mode="OBJECT")

    keys = ("color", "orm", "normal") if detail else ("color", "orm")
    imgs = {}
    for k in keys:
        px = orm_size or size if k == "orm" else size
        imgs[k] = bpy.data.images.new(f"{ob.name}_{k}", px, px)
    for k in keys[1:]:
        imgs[k].colorspace_settings.name = "Non-Color"
    baked, sockets = [], []
    for m in me.materials:
        b = m.node_tree.nodes["Principled BSDF"]
        tgt = m.node_tree.nodes.new("ShaderNodeTexImage")
        tgt.image = imgs["color"]
        m.node_tree.nodes.active = tgt
        if b.inputs["Emission Strength"].default_value > 0 or m.surface_render_method == "BLENDED":
            continue
        baked.append(m)
        nt, N, L = m.node_tree, m.node_tree.nodes.new, m.node_tree.links.new
        base = tuple(b.inputs["Base Color"].default_value)
        # Cloth and skin opt out of chipped paint with m["wear"] = 0.
        wear_, grime_ = m.get("wear", wear), m.get("grime", grime)
        rough0, metal0 = b.inputs["Roughness"].default_value, b.inputs["Metallic"].default_value

        def math_(op, a, c=None, clamp=False):
            n = N("ShaderNodeMath")
            n.operation, n.use_clamp = op, clamp
            for i, v in enumerate((a, c)):
                if v is None:
                    continue
                if isinstance(v, (int, float)):
                    n.inputs[i].default_value = v
                else:
                    L(v, n.inputs[i])
            return n.outputs[0]

        def noise(scale, detail=6):
            n = N("ShaderNodeTexNoise")
            n.inputs["Scale"].default_value, n.inputs["Detail"].default_value = scale, detail
            L(co, n.inputs["Vector"])
            return n.outputs[0]

        def step(v, lo, hi):
            n = N("ShaderNodeMapRange")
            n.interpolation_type = "SMOOTHSTEP"
            n.inputs[1].default_value, n.inputs[2].default_value = lo, hi
            L(v, n.inputs[0])
            return n.outputs[0]

        def mixc(f, a, c):
            n = N("ShaderNodeMix")
            n.data_type = "RGBA"
            for i, v in ((0, f), (6, a), (7, c)):
                if hasattr(v, "is_output"):
                    L(v, n.inputs[i])
                else:
                    n.inputs[i].default_value = v
            return n.outputs[2]

        co = N("ShaderNodeTexCoord").outputs["Object"]
        if ob.get("seed"):       # another stretch of the same weather, so pieces of a kit differ
            shift = N("ShaderNodeVectorMath")
            shift.inputs[1].default_value = (15.0 * ob["seed"], 0, 0)
            L(co, shift.inputs[0])
            co = shift.outputs[0]
        geo = N("ShaderNodeNewGeometry")
        bev = N("ShaderNodeBevel")
        bev.samples = 8
        bev.inputs[0].default_value = wear_width
        dot = N("ShaderNodeVectorMath")
        dot.operation = "DOT_PRODUCT"
        L(bev.outputs[0], dot.inputs[0])
        L(geo.outputs["Normal"], dot.inputs[1])
        edge = step(math_("SUBTRACT", 1.0, dot.outputs["Value"]), 0.01, 0.10)
        ao = N("ShaderNodeAmbientOcclusion")
        ao.samples = 16
        ao.inputs["Distance"].default_value = 0.18
        n1, n2, n3 = noise(noise_scale), noise(noise_scale * 5), noise(noise_scale * 22, 3)
        convex = step(ao.outputs["AO"], 0.55, 0.9)
        chips = math_("MULTIPLY", math_("MULTIPLY", edge, convex), step(n2, 0.42, 0.56))
        spots = step(math_("ADD", math_("MULTIPLY", n1, 0.5), math_("MULTIPLY", n3, 0.5)), 0.64, 0.67)
        worn = math_("MULTIPLY", math_("MAXIMUM", chips, spots), wear_ if metal0 < 0.5 else wear_ * 0.35, True)
        cav = math_("SUBTRACT", 1.0, step(ao.outputs["AO"], 0.25, 0.95))
        dirt = math_("MULTIPLY", math_("ADD", math_("MULTIPLY", cav, 0.75),
                                       math_("MULTIPLY", step(n1, 0.45, 0.75), 0.35)), 0.8 * grime_, True)
        tone = mixc(step(n2, 0.3, 0.7), tuple(c * (0.86 if wear_ else 0.95) for c in base[:3]) + (1,), base)
        if m.get("strands"):     # hair: fine streaks along each lock, see strand_coords()
            at = N("ShaderNodeAttribute")
            at.attribute_name = "strand"
            hn = N("ShaderNodeTexNoise")
            hn.inputs["Scale"].default_value, hn.inputs["Detail"].default_value = 1.0, 5
            L(at.outputs["Vector"], hn.inputs["Vector"])
            tone = mixc(step(hn.outputs[0], 0.34, 0.66), tuple(c * 0.60 for c in base[:3]) + (1,),
                        tuple(min(c * 1.12, 1) for c in base[:3]) + (1,))
        extra = {}
        if detail:
            xyz = N("ShaderNodeSeparateXYZ")
            L(co, xyz.inputs[0])
            extra = detail(m, SimpleNamespace(co_xyz=xyz.outputs, N=N, L=L, math=math_, step=step, mix=mixc, co=co, coarse=n1, mid=n2, fine=n3)) or {}
            if "color" in extra:
                tone = extra["color"](tone)
            bump = N("ShaderNodeBump")
            bump.inputs["Distance"].default_value = 1.0
            if "height" in extra:
                L(extra["height"], bump.inputs["Height"])
            else:
                bump.inputs["Strength"].default_value = 0.0
            L(bev.outputs[0], bump.inputs["Normal"])
            L(bump.outputs[0], b.inputs["Normal"])
        if m.get("decal"):       # a mask projected onto the "front" (-Y) or the "back": file, which, centre x, centre z, width
            f, which, cx, cz, width = m["decal"].split("|")
            back = which == "back"
            tex = N("ShaderNodeTexImage")
            tex.image = bpy.data.images.load(os.path.join(ROOT, f))
            tex.image.colorspace_settings.name = "Non-Color"
            tex.extension = "CLIP"
            # Whoever reads his back sees it from the other side.
            across, width = -float(width) if back else float(width), float(width)
            height = width * tex.image.size[1] / tex.image.size[0]
            pos, uvw = N("ShaderNodeSeparateXYZ"), N("ShaderNodeCombineXYZ")
            L(co, pos.inputs[0])
            L(math_("ADD", math_("DIVIDE", math_("SUBTRACT", pos.outputs[0], float(cx)), across), 0.5), uvw.inputs[0])
            L(math_("ADD", math_("DIVIDE", math_("SUBTRACT", pos.outputs[2], float(cz)), height), 0.5), uvw.inputs[1])
            L(uvw.outputs[0], tex.inputs[0])
            ink = math_("MULTIPLY", tex.outputs[0], math_("GREATER_THAN" if back else "LESS_THAN", pos.outputs[1], 0.0))
            ink = math_("MULTIPLY", ink, math_("ADD", 0.72, math_("MULTIPLY", step(n3, 0.35, 0.6), 0.28)))
            tone = mixc(ink, tone, (*srgb("#1b1c20"), 1))
        col = mixc(worn, tone, (*srgb("#8b8f94"), 1))
        col = mixc(dirt, col, tuple(c * 0.22 + d for c, d in zip(base[:3], (.006, .005, .004))) + (1,))
        rgh = math_("ADD", math_("ADD", rough0 - 0.08, math_("MULTIPLY", n2, 0.16)),
                    math_("SUBTRACT", math_("MULTIPLY", dirt, 0.25), math_("MULTIPLY", worn, 0.2)), True)
        met = math_("SUBTRACT", math_("MAXIMUM", worn, metal0), math_("MULTIPLY", dirt, 0.5), True)
        orm = N("ShaderNodeCombineColor")
        L(ao.outputs["AO"], orm.inputs[0])
        L(rgh, orm.inputs[1])
        L(met, orm.inputs[2])
        em = N("ShaderNodeEmission")
        L(em.outputs[0], nt.nodes["Material Output"].inputs[0])
        sockets.append((nt, em, tgt, {"color": col, "orm": orm.outputs[0]}, b))

    hidden = [o for o in sc.objects if o is not ob and o.type == "MESH" and not o.hide_render]
    for o in hidden:
        o.hide_render = True
    activate(ob)
    for key in keys:
        for nt, em, tgt, src, b in sockets:
            if key == "normal":
                nt.links.new(b.outputs[0], nt.nodes["Material Output"].inputs[0])
            else:
                nt.links.new(src[key], em.inputs[0])
            tgt.image = imgs[key]
            nt.nodes.active = tgt
        for m in me.materials:
            if m not in baked:
                m.node_tree.nodes.active.image = imgs[key]
        kind = "NORMAL" if key == "normal" else "EMIT"
        bpy.ops.object.bake(type=kind, margin=max(6, 6 * size // 2048), use_clear=key != "orm")
        imgs[key].file_format = "JPEG"
        imgs[key].pack()
    for o in hidden:
        o.hide_render = False

    final = bpy.data.materials.new(ob.name + "_baked")
    final.use_nodes = True
    final.use_backface_culling = True
    nt = final.node_tree
    b = nt.nodes["Principled BSDF"]
    c, o_ = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeTexImage")
    c.image, o_.image = imgs["color"], imgs["orm"]
    sep = nt.nodes.new("ShaderNodeSeparateColor")
    nt.links.new(c.outputs[0], b.inputs["Base Color"])
    nt.links.new(o_.outputs[0], sep.inputs[0])
    nt.links.new(sep.outputs[1], b.inputs["Roughness"])
    nt.links.new(sep.outputs[2], b.inputs["Metallic"])
    if detail:
        n_, nm = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeNormalMap")
        n_.image = imgs["normal"]
        nt.links.new(n_.outputs[0], nm.inputs["Color"])
        nt.links.new(nm.outputs[0], b.inputs["Normal"])
    keep = [m for m in me.materials if m not in baked]
    for m in keep:
        for n in [n for n in m.node_tree.nodes if n.type == "TEX_IMAGE"]:
            m.node_tree.nodes.remove(n)
    remap = [0 if m in baked else 1 + keep.index(m) for m in me.materials]
    idx = [remap[p.material_index] for p in me.polygons]
    me.materials.clear()
    for m in [final] + keep:
        me.materials.append(m)
    me.polygons.foreach_set("material_index", idx)
    me.update()


def join(objs, name, origin=(0, 0, 0)):
    activate(objs[0])
    for o in objs:
        o.select_set(True)
    if len(objs) > 1:
        bpy.ops.object.join()
    ob = bpy.context.object
    ob.name = ob.data.name = name
    bpy.context.scene.cursor.location = origin
    bpy.ops.object.origin_set(type="ORIGIN_CURSOR")
    return ob


def armature(name, bones):
    """bones: {name: (parent, head, tail)}"""
    arm = bpy.data.armatures.new(name)
    rig = bpy.data.objects.new(name, arm)
    bpy.context.collection.objects.link(rig)
    activate(rig)
    bpy.ops.object.mode_set(mode="EDIT")
    for n, (parent, head, tail) in bones.items():
        b = arm.edit_bones.new(n)
        b.head, b.tail = head, tail
        if parent:
            b.parent = arm.edit_bones[parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    return rig


def skin(ob, rig):
    ob.parent = rig
    ob.modifiers.new("Armature", "ARMATURE").object = rig


def export(name, objs, images="JPEG", tint=False):
    os.makedirs(MODELS, exist_ok=True)
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
        for c in o.children_recursive:
            c.select_set(True)
    path = os.path.join(MODELS, name + ".glb")
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True,
                              export_yup=True, export_apply=False, export_animations=False,
                              export_tangents=False, export_image_format=images,
                              export_image_quality=88,
                              export_vertex_color="ACTIVE" if tint else "NONE", export_all_vertex_colors=False)
    dg = bpy.context.evaluated_depsgraph_get()
    tris = 0
    for o in bpy.context.selected_objects:
        if o.type == "MESH":
            n = sum(len(p.vertices) - 2 for p in o.evaluated_get(dg).data.polygons)
            print(f"  {o.name}: {n}")
            tris += n
    print(f"MODEL {name}: {tris} tris, {os.path.getsize(path) / 1e6:.2f} MB")


def keep(name, objs, **notes):
    """Leave finished objects in .cache/pieces, for the level library (tools/level/make.sh) to pick up,
    with whatever else it should know about them."""
    path = os.path.join(ROOT, ".cache", "pieces", name + ".blend")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    every = set(objs) | {c for o in objs for c in o.children_recursive}
    text = bpy.data.texts.new("notes")
    text.write(json.dumps(notes))
    bpy.ops.file.pack_all()
    bpy.data.libraries.write(path, every | {text}, fake_user=True, compress=True)
    tris = sum(len(p.vertices) - 2 for o in every if o.type == "MESH" for p in o.data.polygons)
    print(f"MODEL pieces/{name}: {len(every)} objects, {tris} tris, {os.path.getsize(path) / 1e6:.2f} MB")


# --- preview rendering -------------------------------------------------------

def _toonify(m, amount=0.45):
    """Preview only: blend a soft two-band light response over the PBR result.

    The game does the same thing in its shader, so exported materials stay plain PBR.
    """
    nt = m.node_tree
    out = next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None)
    bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if not out or not bsdf or m.surface_render_method == "BLENDED" \
            or bsdf.inputs["Emission Strength"].default_value > 0:
        return
    N, L = nt.nodes.new, nt.links.new
    dif = N("ShaderNodeBsdfDiffuse")
    s2r = N("ShaderNodeShaderToRGB")
    bw = N("ShaderNodeRGBToBW")
    ramp = N("ShaderNodeValToRGB")
    e = ramp.color_ramp.elements
    e[0].position, e[0].color = 0.10, (0.16, 0.18, 0.24, 1)
    e[1].position, e[1].color = 0.17, (0.62, 0.62, 0.64, 1)
    for pos, v in ((0.50, 0.66), (0.58, 1.0)):
        x = e.new(pos)
        x.color = (v, v, v, 1)
    mul = N("ShaderNodeMix")
    mul.data_type, mul.blend_type = "RGBA", "MULTIPLY"
    mul.inputs[0].default_value = 1
    em = N("ShaderNodeEmission")
    mix = N("ShaderNodeMixShader")
    mix.inputs[0].default_value = amount
    if bsdf.inputs["Normal"].is_linked:
        L(bsdf.inputs["Normal"].links[0].from_socket, dif.inputs["Normal"])
    L(dif.outputs[0], s2r.inputs[0])
    L(s2r.outputs[0], bw.inputs[0])
    L(bw.outputs[0], ramp.inputs[0])
    L(ramp.outputs[0], mul.inputs[6])
    src = bsdf.inputs["Base Color"]
    if src.is_linked:
        L(src.links[0].from_socket, mul.inputs[7])
    else:
        mul.inputs[7].default_value = src.default_value
    L(mul.outputs[2], em.inputs[0])
    L(bsdf.outputs[0], mix.inputs[1])
    L(em.outputs[0], mix.inputs[2])
    L(mix.outputs[0], out.inputs[0])


def studio(floor=True, bg="#2b2f36", strength=0.6):
    sc = bpy.context.scene
    sc.render.engine = "BLENDER_EEVEE"
    sc.eevee.taa_render_samples = 48
    sc.eevee.use_raytracing = True
    sc.view_settings.view_transform = "AgX"
    w = bpy.data.worlds.new("w")
    sc.world = w
    w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (*srgb(bg), 1)
    w.node_tree.nodes["Background"].inputs[1].default_value = strength
    if floor:
        bpy.ops.mesh.primitive_plane_add(size=60)
        bpy.context.object.data.materials.append(material("preview_floor", "#4a4e55", 0.9))


def area_light(loc, target, power, size, color="#ffffff"):
    d = bpy.data.lights.new("l", "AREA")
    d.energy, d.size, d.color = power, size, srgb(color)
    o = bpy.data.objects.new("l", d)
    bpy.context.collection.objects.link(o)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()


def key_lights(height=1.2):
    area_light((2.6, 3.2, height + 2.0), (0, 0, height), 330, 1.6, "#fff1e0")
    area_light((-3.4, 1.8, height + 0.6), (0, 0, height), 80, 3.0, "#a9c4ff")
    area_light((-1.4, -3.4, height + 1.8), (0, 0, height), 330, 1.4, "#cfe0ff")


def shot(name, loc, target, lens=60, res=(900, 1200), toon=True):
    os.makedirs(PREVIEWS, exist_ok=True)
    if toon:
        for m in bpy.data.materials:
            if m.use_nodes and not m.get("tooned"):
                _toonify(m)
                m["tooned"] = True
    sc = bpy.context.scene
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    cam.data.lens = lens
    cam.location = loc
    cam.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    sc.camera = cam
    sc.render.resolution_x, sc.render.resolution_y = res
    sc.render.filepath = os.path.join(PREVIEWS, name + ".png")
    bpy.ops.render.render(write_still=True)
