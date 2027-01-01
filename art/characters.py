"""the third and the second, built on the MakeHuman base mesh through MPFB. All source assets are CC0.

blender -b --python art/characters.py -- third|second

ASSETS must point at the unpacked asset packs (see art/build.sh).
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
from mathutils.bvhtree import BVHTree
from common import *

for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
from bl_ext.blender_org.mpfb.services.humanservice import HumanService
from bl_ext.blender_org.mpfb.services.targetservice import TargetService

PACKS = os.environ["ASSETS"]


def asset(rel):
    return os.path.join(PACKS, rel)


def cloth_mat(name, color, rough=0.9, grime=0.45, **props):
    """props: fabric= picks the surface in fabric(), below."""
    m = material(name, color, rough)
    for k, v in props.items():
        m[k] = v
    m["wear"], m["grime"] = 0.0, grime
    m.use_backface_culling = False
    return m


# --- body --------------------------------------------------------------------

def make_body(macros, targets=()):
    d = TargetService.get_default_macro_info_dict()
    race = macros.pop("race", None)
    d.update(macros)
    if race:
        d["race"] = race
    body = HumanService.create_human(macro_detail_dict=d)
    for name, w in targets:
        path = TargetService.target_full_path(name)
        TargetService.load_target(body, path, weight=w, name=name)
    rig = HumanService.add_builtin_rig(body, "game_engine")
    return body, rig


def wear(body, rel):
    ob = HumanService.add_mhclo_asset(asset(rel), body, subdiv_levels=0)
    for m in [m for m in ob.modifiers if m.type != "ARMATURE"]:
        ob.modifiers.remove(m)
    return ob


def set_material(ob, m):
    ob.data.materials.clear()
    ob.data.materials.append(m)
    ob.data.polygons.foreach_set("material_index", [0] * len(ob.data.polygons))


def bone(rig, name):
    b = rig.data.bones[name]
    return b.head_local.copy(), b.tail_local.copy()


def shaped(body):
    """The body's vertices with its shape targets applied, before they are baked."""
    ks = body.data.shape_keys
    if not ks:
        return [v.co.copy() for v in body.data.vertices]
    get = lambda k: np.array([d.co for d in k.data])
    base = get(ks.key_blocks[0])
    return [Vector(c) for c in base + sum((get(k) - base) * k.value for k in ks.key_blocks[1:])]


def weights(ob, names):
    idx = {ob.vertex_groups[n].index for n in names if n in ob.vertex_groups}
    return np.array([sum(g.weight for g in v.groups if g.group in idx) for v in ob.data.vertices])


def keep_faces(ob, mask):
    """Keep faces whose vertices are all in mask."""
    bm = bmesh.new()
    bm.from_mesh(ob.data)
    bm.verts.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if not all(mask[v.index] for v in f.verts)], context="FACES")
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(ob.data)
    bm.free()


# --- clothing ----------------------------------------------------------------

def loops(bm):
    """Boundary loops as lists of edges, largest first."""
    left, out = {e for e in bm.edges if e.is_boundary}, []
    while left:
        stack, loop = [left.pop()], []
        while stack:
            e = stack.pop()
            loop.append(e)
            for v in e.verts:
                for x in v.link_edges:
                    if x in left:
                        left.remove(x)
                        stack.append(x)
        out.append(loop)
    return sorted(out, key=len, reverse=True)


def centre(edges):
    vs = {v for e in edges for v in e.verts}
    return sum((v.co for v in vs), Vector()) / len(vs)


def even(vs, c):
    """Take the wobble out of a ring: smooth its radius and height around the centre."""
    vs = sorted(vs, key=lambda v: math.atan2(v.co.x - c.x, v.co.y - c.y))
    q = np.array([(math.hypot(v.co.x - c.x, v.co.y - c.y), v.co.z) for v in vs])
    for _ in range(max(6, len(vs) // 3)):
        q = q * .5 + (np.roll(q, 1, 0) + np.roll(q, -1, 0)) * .25
    for v, (rad, z) in zip(vs, q):
        d = Vector((v.co.x - c.x, v.co.y - c.y, 0)).normalized() * rad
        v.co = Vector((c.x + d.x, c.y + d.y, z))


def extend(bm, edges, steps, tidy=False):
    """Extrude a boundary loop through steps of (offset, radial scale about the loop centre)."""
    for i, (off, k) in enumerate(steps):
        r = bmesh.ops.extrude_edge_only(bm, edges=edges)["geom"]
        vs = [g for g in r if isinstance(g, bmesh.types.BMVert)]
        edges = [g for g in r if isinstance(g, bmesh.types.BMEdge) and g.is_boundary]
        c = sum((v.co for v in vs), Vector()) / len(vs)
        for v in vs:
            v.co = c + (v.co - c) * k + off
        if tidy and i == 0:
            even(vs, c + off)
    return edges


def ringed(bm, edges, d, rows, axis=None, soft=2):
    """Grow a boundary loop along d through (distance, radius) rows. A radius of 0 < k is k times the loop's
    own; a negative one is metres. The rows flatten and round out over the first few, so bands sit level.
    axis moves the middle over to a line (a wrist, say) as it goes."""
    d = Vector(d).normalized()
    c = centre(edges)
    at = {}
    for v in {v for e in edges for v in e.verts}:
        q = v.co - c
        h = q.dot(d)
        q -= d * h
        at[tuple(v.co)] = (q.normalized(), q.length, h)
    mean = sum(x[1] for x in at.values()) / len(at)
    aside = Vector()
    if axis is not None:
        aside = axis - c
        aside -= d * aside.dot(d)
    for i, (far, rad) in enumerate(rows):
        f = min(1, (i + 1) / soft)
        r = bmesh.ops.extrude_edge_only(bm, edges=edges)["geom"]
        edges = [g for g in r if isinstance(g, bmesh.types.BMEdge) and g.is_boundary]
        now = {}
        for v in [g for g in r if isinstance(g, bmesh.types.BMVert)]:
            q, own, h = at[tuple(v.co)]
            size = -rad if rad < 0 else (own + (mean - own) * (f if axis is not None else 0)) * rad
            v.co = c + aside * f + q * size + d * (far + h * (1 - f))
            now[tuple(v.co)] = (q, own, h)
        at = now
    return edges


def trim(bm, loop, depth, radius):
    """Cut a rolled hem off so the edge can be extended cleanly."""
    c = centre(loop)
    pts = np.array([v.co - c for v in {v for e in loop for v in e.verts}])
    n = Vector(np.linalg.svd(pts, full_matrices=False)[2][2])
    near = [f for f in bm.faces if (f.calc_center_median() - c).length < radius]
    inside = sum((f.calc_center_median() for f in near), Vector()) / len(near)
    if n.dot(inside - c) > 0:
        n = -n
    geom = near + list({e for f in near for e in f.edges}) + list({v for f in near for v in f.verts})
    bmesh.ops.bisect_plane(bm, geom=geom, plane_co=c - n * depth, plane_no=n, clear_outer=True)


def throat(rig):
    """Height just under the jaw. The head bone starts at mouth height, so it is no use for this."""
    return bone(rig, "neck_01")[0].lerp(bone(rig, "head")[0], .15).z


def new_mesh(name, verts, faces, mat, group="head", strand=None):
    """A smooth mesh that rides on one bone. strand: noise coordinates for each vertex, see hair_detail()."""
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(v) for v in verts], [], faces)
    me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
    if strand is not None:
        me.attributes.new("strand", "FLOAT_VECTOR", "POINT").data.foreach_set("vector", np.array([tuple(q) for q in strand], np.float32).ravel())
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    me.materials.append(mat)
    ob.vertex_groups.new(name=group).add(range(len(me.vertices)), 1, "REPLACE")
    return ob


def blades(paths):
    """Hairs as thin ridged ribbons. paths: (points, outward directions, half width, seed) each.
    Returns vertices, faces and a place in hair_picture() for each vertex."""
    V, F, C = [], [], []
    for pts, outs, w, seed in paths:
        n = len(pts)
        base = len(V)
        for i, (p, o) in enumerate(zip(pts, outs)):
            d = (pts[min(i + 1, n - 1)] - pts[max(i - 1, 0)]).normalized()
            x = o.cross(d).normalized()
            t = i / (n - 1)
            k = w * min(1, .45 + t * 3) * max(.04, (1 - t ** 2.2))      # thin at the root, needle at the tip
            for q, up in ((-1, 0), (0, .55), (1, 0)):
                V.append(p + x * q * k + o * up * k)
                C.append((.02 + .96 * (seed % 1) + q * .006, .01 + .98 * t))
        for i in range(n - 1):
            for q in (0, 1):
                j = base + i * 3 + q
                F.append((j, j + 1, j + 4, j + 3))
    return V, F, C


def hair_picture(color, size=512):
    """What the loose strands are drawn with: every column is another hair, darker at the root and paler at the tip."""
    rng = np.random.default_rng(8)
    tone = np.repeat(rng.normal(0, 1, size // 4), 4) * .10 + rng.normal(0, 1, size) * .07
    grain = np.cumsum(rng.normal(0, .010, (size, size)), 0)
    grain -= grain.mean(0)
    t = np.linspace(0, 1, size)[:, None]
    k = (.66 + .44 * np.clip(t * 2.2, 0, 1) ** .8 + .10 * t) * (1 + tone[None] + grain * .5)
    c = np.array(color)[None, None] * k[..., None]
    c[..., 2] *= (1 + .10 * np.clip(-tone, -.2, .2) / .1)[None]
    return picture("second_strands_color", c)


def comb(hair, body, rig, loose):
    """Turn a wig of thick clay locks into combed hair.

    Every lock keeps its place and sweep, but narrows to a point; hundreds of fine strands are laid along it,
    some straying; a cap of short hair closes the gaps at the scalp, and wisps break up the hairline.
    """
    import heapq
    import random
    rnd = random.Random(5)
    me = hair.data
    mat = me.materials[0]
    co = [v.co.copy() for v in me.vertices]
    near = [set() for _ in co]
    for e in me.edges:
        a, b = e.vertices
        near[a].add(b), near[b].add(a)
    top = max(q.z for q in co)
    heart = Vector((0, (min(q.y for q in co) + max(q.y for q in co)) / 2, top - .10))
    crown = Vector((0, heart.y + .035, top))
    strand, spot = [None] * len(co), [None] * len(co)

    def walk(start, isl):
        dist, heap = {start: 0.0}, [(0.0, start)]
        while heap:
            d, i = heapq.heappop(heap)
            if d > dist[i]:
                continue
            for j in near[i]:
                e = d + (co[i] - co[j]).length
                if e < dist.get(j, 9):
                    dist[j] = e
                    heapq.heappush(heap, (e, j))
        return dist
    seen, locks = set(), []
    for i in range(len(co)):
        if i in seen:
            continue
        isl = list(walk(i, None))
        seen.update(isl)
        locks.append(isl)
    paths, B = [], 9
    for k, isl in enumerate(locks):
        far = lambda i: max(walk(i, None).items(), key=lambda x: x[1])[0]
        a = far(isl[0])
        b = far(a)
        if (co[a] - crown).length > (co[b] - crown).length:
            a, b = b, a
        da, db = walk(a, None), walk(b, None)
        t = {i: da[i] / max(da[i] + db[i], 1e-6) for i in isl}
        L = da[b]
        mids = np.zeros((B, 3))
        for j in range(B):       # the middle of the lock along its length
            w = np.array([math.exp(-((t[i] - j / (B - 1)) * B * .8) ** 2) for i in isl])
            mids[j] = (w[:, None] * np.array([co[i] for i in isl])).sum(0) / max(w.sum(), 1e-9)
        ax = np.linspace(0, 1, B)

        def mid(u):
            c = Vector([float(np.interp(min(u, 1), ax, mids[:, q])) for q in range(3)])
            return c + Vector(mids[-1] - mids[-2]) * max(0, u - 1) * (B - 1) * .8
        flat = np.array([co[i] - mid(t[i]) for i in isl])
        minor = np.linalg.svd(flat, full_matrices=False)[2]
        turn_ = rnd.uniform(.50, .66)
        for i, f in zip(isl, flat):
            u = t[i]
            q = max(0, (u - turn_) / (1 - turn_))
            m_ = mid(u)
            spot[i] = (u, k, L)
            strand[i] = (u * L * 6 + k * 7.3, float(f @ minor[0]) * 420 + k * 3.1, float(f @ minor[1]) * 420)
            co[i] = m_ + (co[i] - m_) * (1 - .90 * q ** 1.4) + Vector(mids[-1] - mids[-2]) * q * .35
        faces = [tuple(p.vertices) for p in me.polygons if p.vertices[0] in t]
        idx = {i: j for j, i in enumerate(isl)}
        tree = BVHTree.FromPolygons([co[i] for i in isl], [tuple(idx[v] for v in f) for f in faces])
        width = float(np.abs(flat @ minor[0]).max())
        for _ in range(int(12 + L * width * 3400)):
            u0 = rnd.uniform(-.02, .50)
            u1 = min(1.03, u0 + rnd.uniform(.42, 1.0))
            stray = rnd.random() < .12
            across = minor[0] * rnd.uniform(-1, 1) * width
            lift = rnd.uniform(.0006, .0019)
            wave, phase = rnd.uniform(0, .0012), rnd.uniform(0, 6)
            pts, outs = [], []
            n = 6
            for j in range(n):
                q = j / (n - 1)
                u = u0 + (u1 - u0) * q
                m_ = mid(u)
                out = (m_ - heart).normalized()
                k_ = 1 - .85 * max(0, (u - turn_) / (1 - turn_)) ** 1.4
                p = m_ + Vector(across) * max(k_, .05)
                hit = tree.ray_cast(p + out * .05, -out, .1)[0]
                p = (hit if hit and u <= 1 else p) + out * (lift + (.0040 * q ** 2 if stray else 0) - (.0012 if j == 0 else 0))
                p += Vector(minor[0]) * wave * math.sin(phase + q * 5)
                pts.append(p), outs.append(out)
            # Ends that found no surface are pulled into line with the rest.
            for _ in range(2):
                pts = [pts[0]] + [(pts[j - 1] + pts[j] * 2 + pts[j + 1]) / 4 for j in range(1, n - 1)] + [pts[-1]]
            path = (pts, outs, rnd.uniform(.0009, .0023) * (.5 if stray else 1), rnd.random())
            paths.append((path, k, u0, u1))
    for v, c in zip(me.vertices, co):
        v.co = c
    me.attributes.new("strand", "FLOAT_VECTOR", "POINT").data.foreach_set("vector", np.array(strand, np.float32).ravel())
    me.attributes.new("lock", "FLOAT_VECTOR", "POINT").data.foreach_set("vector", np.array(spot, np.float32).ravel())
    me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))

    # The cap: scalp that lies close under the hair.
    wig = BVHTree.FromPolygons(co, [tuple(p.vertices) for p in me.polygons])
    scalp = weights(body, ["head"]) > .5
    isb = weights(body, ["body"]) > .5
    eye = np.array([v.co for v in body.data.vertices])[weights(body, ["helper-l-eye"]) > .5].mean(0)
    under = {}
    for v in body.data.vertices:
        if scalp[v.index] and isb[v.index] and v.co.z > eye[2] - .045 and v.co.y > eye[1] + .012:
            hit = wig.ray_cast(v.co + v.normal * .0005, v.normal, .035)
            front = v.normal.y < -.30 and v.co.z < eye[2] + .062
            under[v.index] = hit[0] is not None and not front
    fs = [tuple(p.vertices) for p in body.data.polygons if all(under.get(i) for i in p.vertices)]
    # Only the big piece: no crumbs behind the ears.
    group = {}
    for f in fs:
        for i in f:
            group.setdefault(i, i)

    def root(i):
        while group[i] != i:
            i = group[i]
        return i
    for f in fs:
        for i in f[1:]:
            group[root(i)] = root(f[0])
    size = {}
    for i in group:
        size[root(i)] = size.get(root(i), 0) + 1
    main = max(size, key=size.get)
    fs = [f for f in fs if root(f[0]) == main]
    used = sorted({i for f in fs for i in f})
    idx = {i: j for j, i in enumerate(used)}
    V = [body.data.vertices[i].co + body.data.vertices[i].normal * .0022 for i in used]
    C = [((v - crown).length * 8, math.atan2(v.x - crown.x, v.y - crown.y) * 60, 0) for v in V]
    cap = new_mesh("cap", V, [tuple(idx[i] for i in f) for f in fs], mat, strand=C)

    # Wisps along the hairline: short, thin, growing out of the skin back into the hair.
    count = {}
    for f in fs:
        for i, j in zip(f, f[1:] + f[:1]):
            count[frozenset((i, j))] = count.get(frozenset((i, j)), 0) + 1
    fine = []
    for e in [tuple(e) for e, c in count.items() if c == 1]:
        a, b = (body.data.vertices[i] for i in e)
        if min(a.co.z, b.co.z) < eye[2] - .005:      # not round the ears or on the nape
            continue
        for _ in range(max(2, int((a.co - b.co).length / .0017))):
            r = rnd.random()
            n = a.normal.lerp(b.normal, r).normalized()
            in_ = (crown - a.co)
            in_ = (in_ - n * in_.dot(n)).normalized()
            side = n.cross(in_)
            p = a.co.lerp(b.co, r) - in_ * rnd.uniform(-.005, .0025) - n * .0008
            d = (in_ + side * rnd.uniform(-.55, .55)).normalized()
            length, rise = rnd.uniform(.014, .030), rnd.uniform(.18, .45)
            pts = [p + d * length * q + n * (rise * length * math.sin(q * 2.2)) for q in (0, .33, .67, 1)]
            fine.append((pts, [n] * 4, rnd.uniform(.00025, .0006), rnd.random()))
    # Nothing may float: a strand keeps to its lock, and a wisp must reach the hair.
    off = lambda p: (wig.find_nearest(p)[3] or 9)
    paths = [(path, k, a, b) for path, k, a, b in paths if max(off(p) for p in path[0]) < .0065]
    fine = [q for q in fine if off(q[0][-1]) < .005]
    out = []
    for name, group_ in (("strands", [p for p, *_ in paths]), ("wisps", fine)):
        V, F, C = blades(group_)
        o = new_mesh(name, V, F, loose)
        uv = o.data.uv_layers.new(name="UVMap")
        for l in o.data.loops:
            uv.data[l.index].uv = C[l.vertex_index]
        out.append(o)
        print("HAIR", name, len(group_), "tris", len(F) * 2)
    swing(hair, out[0], paths, rig)
    for o in [cap] + out:       # outward, whichever way each ribbon was built
        bm = edit(o)
        bm.normal_update()
        bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if f.normal.dot(f.calc_center_median() - heart) < 0])
        bm.to_mesh(o.data)
        bm.free()
    return cap, out


def hair_detail(m, n):
    """Fine hairs along each lock, from the coordinates comb() leaves."""
    at = n.N("ShaderNodeAttribute")
    at.attribute_name = "strand"
    out = []
    for scale, det in ((1.0, 5), (.16, 2)):
        tx = n.N("ShaderNodeTexNoise")
        tx.inputs["Scale"].default_value, tx.inputs["Detail"].default_value = scale, det
        n.L(at.outputs["Vector"], tx.inputs["Vector"])
        out.append(tx.outputs[0])
    hairs, bands = out
    base = tuple(m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value)[:3]

    def color(t):
        t = n.mix(n.math("MULTIPLY", n.step(bands, .42, .66), .55), t, (base[0] * .56, base[1] * .50, base[2] * .42, 1))
        return n.mix(n.math("MULTIPLY", n.step(hairs, .56, .74), .45), t, (*(min(c * 1.30 + .03, 1) for c in base), 1))
    return {"height": n.math("MULTIPLY", hairs, .0011), "color": color}


def sink(ob, where, depth):
    """Pull skin inwards where cloth covers it."""
    ob.data.update()
    ns = [v.normal.copy() for v in ob.data.vertices]
    for v in ob.data.vertices:
        k = where(v.co)
        if k:
            v.co -= ns[v.index] * depth * k


def loosen(bm, amount):
    bm.normal_update()
    moves = [(v, v.normal * amount(v.co)) for v in bm.verts]
    for v, d in moves:
        v.co += d


def edit(ob):
    bm = bmesh.new()
    bm.from_mesh(ob.data)
    return bm


def commit(ob, bm):
    # Garments are open shells, so "outside" is ambiguous. Settle it on the upper torso or hips.
    bm.normal_update()
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    zs = [v.co.z for v in bm.verts]
    mid = min(zs) + (max(zs) - min(zs)) * .6
    near = [f for f in bm.faces if abs(f.calc_center_median().x) < .2 and f.calc_center_median().z > mid]
    if sum(f.normal.xy.dot(f.calc_center_median().xy) * f.calc_area() for f in near) < 0:
        bmesh.ops.reverse_faces(bm, faces=bm.faces)
    bm.to_mesh(ob.data)
    bm.free()
    ob.data.polygons.foreach_set("use_smooth", [True] * len(ob.data.polygons))


def subdivide(ob, levels=1):
    m = ob.modifiers.new("sub", "SUBSURF")
    m.levels = m.render_levels = levels
    activate(ob)
    bpy.ops.object.modifier_move_to_index(modifier="sub", index=0)
    bpy.ops.object.modifier_apply(modifier="sub")


def drape(ob, colliders, pin, frames=34, slack=0.05, stiffness=12, gap=0.006):
    """Let the garment settle on the body. slack adds spare cloth, which is what makes folds."""
    added = []
    for c in colliders:
        c.modifiers.new("Collision", "COLLISION")
        c.collision.thickness_outer = gap
        c.collision.cloth_friction = 12
        added.append(c)
    g = ob.vertex_groups.new(name="pin")
    for v in ob.data.vertices:
        w = pin(v.co)
        if w > 0:
            g.add([v.index], min(w, 1), "REPLACE")
    m = ob.modifiers.new("Cloth", "CLOTH")
    s = m.settings
    s.quality, s.mass = 7, 0.35
    s.tension_stiffness = s.compression_stiffness = stiffness
    s.shear_stiffness, s.bending_stiffness = stiffness * .5, 0.35
    s.vertex_group_mass = "pin"
    s.shrink_min = -slack
    s.effector_weights.gravity = 0.8
    m.collision_settings.collision_quality = 3
    m.collision_settings.distance_min = gap
    m.collision_settings.use_self_collision = False
    sc = bpy.context.scene
    sc.frame_start, sc.frame_end = 1, frames
    m.point_cache.frame_start, m.point_cache.frame_end = 1, frames
    for f in range(1, frames + 1):
        sc.frame_set(f)
    activate(ob)
    bpy.ops.object.modifier_apply(modifier="Cloth")
    ob.vertex_groups.remove(ob.vertex_groups["pin"])
    sc.frame_set(1)
    for c in added:
        c.modifiers.remove(c.modifiers["Collision"])


def remember(ob):
    """Keep the shape as cut, before it is draped: the fabric's ribs and seams are laid out on that."""
    a = ob.data.attributes.new("rest", "FLOAT_VECTOR", "POINT")
    co = np.empty(len(ob.data.vertices) * 3, np.float32)
    ob.data.vertices.foreach_get("co", co)
    a.data.foreach_set("vector", co)


def rest_of(ob):
    """Where every vertex was when remember() was called."""
    return [Vector(d.vector) for d in ob.data.attributes["rest"].data]


def settle(ob, sweeps, pin, colliders=(), gap=.004):
    """Take the crumples out of a draped garment but leave its folds: smooth how far the cloth moved,
    not the cloth. Bands named by pin go back to their clean cut. Then lift it clear of what is under it."""
    me = ob.data
    was = np.array(rest_of(ob))
    now = np.array([v.co for v in me.vertices])
    ed = np.array([e.vertices for e in me.edges])
    n = np.bincount(ed.ravel(), minlength=len(was))[:, None]
    d = now - was
    keep = np.array([1 - pin(Vector(c)) for c in was])[:, None]
    for _ in range(sweeps):
        s = np.zeros_like(d)
        np.add.at(s, ed[:, 0], d[ed[:, 1]])
        np.add.at(s, ed[:, 1], d[ed[:, 0]])
        d = (d * .5 + s / np.maximum(n, 1) * .5)
    d *= keep
    def spread(x, times):
        for _ in range(times):
            s = np.zeros_like(x)
            np.add.at(s, ed[:, 0], x[ed[:, 1]])
            np.add.at(s, ed[:, 1], x[ed[:, 0]])
            x = x * .5 + s / np.maximum(n, 1) * .5
        return x
    co = was + d
    for turn in range(4 if colliders else 0):      # push, and share each push with the cloth around it
        push = np.zeros_like(co)
        for tree, top in colliders:
            for i, c in enumerate(co):
                hit, nrm, *_ = tree.find_nearest(Vector(c), .05)
                if hit and hit.z < top:
                    short = gap - (Vector(c) - hit).dot(nrm)
                    if short > 0 and short > np.linalg.norm(push[i]):
                        push[i] = nrm * short
        co = co + (push if turn == 3 else spread(push, 4) * 1.6)
    for v, c in zip(me.vertices, co):
        v.co = c
    me.update()


def smooth(ob, factor=0.4, repeat=2):
    m = ob.modifiers.new("smooth", "SMOOTH")
    m.factor, m.iterations = factor, repeat
    activate(ob)
    bpy.ops.object.modifier_apply(modifier="smooth")


def turn_in(ob, depth=0.02, thick=0.005, skip_small=8):
    """Fold every open edge inwards so cloth has thickness where you can see it."""
    bm = edit(ob)
    bm.normal_update()
    for lp in loops(bm):
        if len(lp) < skip_small:
            continue
        inward = {}
        for e in lp:
            f = e.link_faces[0]
            d = (f.calc_center_median() - (e.verts[0].co + e.verts[1].co) / 2)
            for v in e.verts:
                inward.setdefault(v.co.copy().freeze(), []).append((d.normalized(), v.normal.copy()))
        edges = lp
        for fold in (False, True):
            r = bmesh.ops.extrude_edge_only(bm, edges=edges)["geom"]
            edges = [g for g in r if isinstance(g, bmesh.types.BMEdge) and g.is_boundary]
            for v in (g for g in r if isinstance(g, bmesh.types.BMVert)):
                ds = inward[v.co.copy().freeze()]
                if fold:
                    v.co += sum((d for d, _ in ds), Vector()).normalized() * depth
                else:
                    v.co -= sum((n for _, n in ds), Vector()).normalized() * thick
                    inward[v.co.copy().freeze()] = ds
    bm.normal_update()
    bm.to_mesh(ob.data)
    bm.free()


# The sweater's own neckline only stands up inside the turtleneck, which is roll_collar().
STAND = [(Vector((0, dy, dz)), k) for dz, k, dy in ((.018, .93, -.004), (.020, .95, -.005), (.016, .97, -.004))]


def roll_collar(top, body, rig, mat, height=.060, flare=0.0):
    """A turtleneck folded over on itself: one thick soft band, shaped to the neck it sits on. `flare` is how much
    wider it stands at the top."""
    base, up = bone(rig, "neck_01")[0], bone(rig, "head")[0]
    axis = (up - base).normalized()
    side = Vector((1, 0, 0))
    front = side.cross(axis).normalized()
    if front.y > 0:
        front = -front
    c = base + axis * .010
    N = 60
    # Radius of the neck by direction, from the body, smoothed.
    rad = [[] for _ in range(N)]
    is_body = weights(body, ["body"]) > .5
    for v in body.data.vertices:
        q = v.co - c
        if is_body[v.index] and .022 < q.dot(axis) < .050 and abs(v.co.x) < .09:
            rad[int(math.atan2(q.dot(side), q.dot(front)) / math.tau * N) % N].append((q - axis * q.dot(axis)).length)
    known = [(i, max(x)) for i, x in enumerate(rad) if x]
    ks, vs = np.array([k for k, _ in known]), np.array([x for _, x in known])
    R = np.interp(np.arange(N), np.concatenate([ks - N, ks, ks + N]), np.tile(vs, 3))
    for _ in range(30):
        R = R * .5 + (np.roll(R, 1) + np.roll(R, -1)) * .25
    print("NECK radius", R.min(), R.max())
    prof = [(.004, .000), (.005, .5), (.005, .90), (.009, .985), (.0155, .985), (.0205, .90), (.0225, .65), (.0225, .35), (.0205, .10), (.0165, -.02), (.0100, -.03)]
    bm = bmesh.new()
    rings = []
    for i in range(N):
        a = math.tau * i / N
        d = side * math.sin(a) + front * math.cos(a)
        slack = .0016 * math.sin(a * 3 + .6) + .0010 * math.sin(a * 7)       # knitwear never sits level
        rings.append([bm.verts.new(c + d * (R[i] + o + flare * max(h, 0) ** 2) + axis * (h * height + slack * (1 + h))) for o, h in prof])
    for A, B in zip(rings, rings[1:] + rings[:1]):
        for k in range(len(prof)):
            m_ = (k + 1) % len(prof)
            bm.faces.new((A[k], B[k], B[m_], A[m_])).smooth = True
    bm.normal_update()
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new("collar")
    bm.to_mesh(me)
    ob = bpy.data.objects.new("collar", me)
    bpy.context.collection.objects.link(ob)
    me.materials.append(mat)
    # It rides on the neck, with a little of the chest so the bottom edge stays down.
    for n in ("neck_01", "spine_03"):
        ob.vertex_groups.new(name=n)
    for v in me.vertices:
        h = max(0, min(1, (v.co - c).dot(axis) / height))
        ob.vertex_groups["neck_01"].add([v.index], .45 + .55 * h, "REPLACE")
        ob.vertex_groups["spine_03"].add([v.index], .55 - .55 * h, "REPLACE")

    def at(co):
        q = co - c
        return math.atan2(q.dot(side), q.dot(front)) / math.tau, co.z, 0, -.05, -1, 1
    cloth_coords(ob, at)
    return ob


def sweater(body, rig, collar, hem, fit):
    ob = wear(body, "x_shirts01/clothes/toigo_fisherman_sweater/toigo_fisherman_sweater.mhclo")
    bm = edit(ob)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    for lp in [l for l in loops(bm) if len(l) >= 8]:
        c = centre(lp)
        if abs(c.x) > .2:
            trim(bm, lp, .110, .20)
        elif c.z < 1.4:
            trim(bm, lp, .06, .4)
    z_sh, z_hem = bone(rig, "upperarm_l")[0].z, bone(rig, "pelvis")[0].z
    skin_co = shaped(body)
    on_hand = weights(body, ["body"]) > .5

    def amount(co):
        t = max(0, min(1, (z_sh - co.z) / (z_sh - z_hem)))
        side = max(0, min(1, (abs(co.x) - .20) / .25))
        return fit[0] + (fit[1] - fit[0]) * max(t * (1 - side), side * .7)
    loosen(bm, amount)
    for lp in loops(bm):
        c = centre(lp)
        if len(lp) < 8:
            bmesh.ops.holes_fill(bm, edges=lp, sides=8)
        elif abs(c.x) > .2:
            s = "l" if c.x > 0 else "r"
            a, _ = bone(rig, "lowerarm_" + s)
            b, _ = bone(rig, "middle_01_" + s)
            d = (b - a).normalized()
            wrist = bone(rig, "hand_" + s)[0]
            # The cuff is a level ribbed band that grips the wrist, and the sleeve blouses over it.
            reach = max((q - wrist - d * (q - wrist).dot(d)).length for q, w in zip(skin_co, on_hand) if w and (q - wrist).length < .07 and -.035 < (q - wrist).dot(d) < -.008)
            # Stop before the wrist turns, clear of the thumb and the glove strap.
            cuff, far = reach + .008, (wrist - c).dot(d) - .012
            rows = [(far - .100, .97), (far - .084, .90), (far - .068, .80)]
            ringed(bm, lp, d, rows + [(far - .055, -cuff * 1.03), (far - .035, -cuff), (far - .015, -cuff), (far, -cuff * 1.03)], axis=wrist, soft=5)
        elif c.z > z_sh:
            extend(bm, lp, collar, tidy=True)
        else:
            far = hem + .06
            ringed(bm, lp, (0, 0, -1), [(far * .18, 1.02), (far * .36, 1.045), (far - .088, 1.06), (far - .077, 1.045), (far - .068, 1.012),
                                        (far - .045, 1.0), (far - .020, 1.0), (far, 1.005)])
    zn = bone(rig, "neck_01")[0].z
    for _ in range(24):       # the original neckband is a step in the cloth
        near = [v for v in bm.verts if zn - .11 < v.co.z < zn + .03 and abs(v.co.x) < .13 and not v.is_boundary]
        bmesh.ops.smooth_vert(bm, verts=near, factor=.5, use_axis_x=True, use_axis_y=True, use_axis_z=True)
    commit(ob, bm)
    subdivide(ob)
    remember(ob)
    return ob


def sweater_pin(ob, rig):
    """Collar, hem band and cuffs hold their place, so the cloth between them blouses."""
    zc, zs = bone(rig, "neck_01")[0].z, bone(rig, "upperarm_l")[0].z
    low = min(v.co.z for v in ob.data.vertices if abs(v.co.x) < .12)
    out = max(abs(v.co.x) for v in ob.data.vertices)

    def pin(c):
        ramp = lambda v, a, b: max(0, min(1, (v - a) / (b - a)))
        neck = ramp(c.z, zc - .05, zc - .01) * ramp(abs(c.x), .19, .10)
        yoke = .5 * ramp(c.z, zs - .02, zs + .04) * ramp(abs(c.x), .26, .16)
        if max(neck, yoke) > 0:
            return max(neck, yoke)
        if abs(c.x) < .3 and c.z < low + .10:
            return min(1, (low + .10 - c.z) / .03)
        if abs(c.x) > out - .065:
            return min(1, (abs(c.x) - out + .065) / .02)
        return 0
    return pin


def hem_pin(ob):
    """Trouser hems keep their cut."""
    low = min(q.z for q in rest_of(ob))
    return lambda c: .6 * max(0, min(1, (low + .22 - c.z) / .18))


def fitted(top, flesh, rig, keep=.35, close=.010):
    """Take the sleeves in: a knit hangs on the shoulder and the arm, it does not stand off them. The cuffs stay."""
    out = max(abs(v.co.x) for v in top.data.vertices)
    for s, sx in (("l", 1), ("r", -1)):
        a, b = bone(rig, "upperarm_" + s)
        d = (b - a).normalized()
        for v in top.data.vertices:
            if v.co.x * sx < .1:
                continue
            along = (v.co - a).dot(d)
            k = ease(along, -.03, .09) * ease(out - .075 - abs(v.co.x), 0, .06)
            if k <= 0:
                continue
            q, n, _, gap = flesh.find_nearest(v.co)
            if gap > close and (v.co - q).dot(n) > 0:
                v.co = v.co.lerp(q + (v.co - q) / gap * (close + (gap - close) * keep), k)


def drape_fix(body, top, legs, rig, smooth_legs):
    flesh = keep_tree(body, weights(body, ["body"]) > .5)
    fitted(top, flesh, rig)
    settle(legs, smooth_legs, hem_pin(legs), [(flesh, 9)], .003)
    # The waistband under the sweater must not press its edge through.
    settle(top, 8, sweater_pin(top, rig), [(flesh, 9), (tree_of(legs), max(v.co.z for v in legs.data.vertices) - .03)], .004)


def tuck(legs, top, rig, deep=.016):
    """What the sweater always covers is a little thinner than it would be, so it has room under there when he moves."""
    low = min(v.co.z for v in top.data.vertices if abs(v.co.x) < .12)
    ns = [v.normal.copy() for v in legs.data.vertices]
    for v, n in zip(legs.data.vertices, ns):
        v.co -= n * deep * ease(v.co.z - low, -.012, .030)
    # A waistband or a button whose own normal looks elsewhere would still come through: behind the knit with it.
    knit = tree_of(top)
    for v in legs.data.vertices:
        k = ease(v.co.z - low, .010, .040)
        if k > 0:
            q, n, _, _ = knit.find_nearest(v.co)
            out = (v.co - q).dot(n) + .004
            if .004 < out < .05 and abs(n.z) < .8:            # through already, or all but
                v.co -= n * out * k

    activate(rig)
    bpy.ops.object.mode_set(mode="EDIT")
    for side in ("l", "r"):
        thigh = rig.data.edit_bones["thigh_" + side]
        fold = rig.data.edit_bones.new("fold_" + side)
        fold.head, fold.tail, fold.parent = thigh.head, thigh.tail, thigh
        group = legs.vertex_groups[thigh.name]
        front = legs.vertex_groups.new(name=fold.name)
        for v in legs.data.vertices:
            d = v.co - thigh.head
            share = ease(-d.y, -.025, .085) * ease(d.z, -.34, -.20)
            if share > 0:
                for g in v.groups:
                    if g.group == group.index:
                        w = g.weight * share
                        g.weight -= w
                        front.add([v.index], w, "REPLACE")
                        break
    bpy.ops.object.mode_set(mode="OBJECT")


def limb_frame(points, ref):
    """Follow a chain of joints. Returns co -> (metres along it, turns around it, distance from it)."""
    P = [Vector(p) for p in points]
    ref = Vector(ref)

    def at(co):
        best, run = None, 0
        for i, (a, b) in enumerate(zip(P, P[1:])):
            d = (b - a).normalized()
            s = (co - a).dot(d)
            k = max(0 if i else -9, min((b - a).length if i < len(P) - 2 else 9, s))
            off = co - (a + d * k)
            if best is None or off.length < best[0]:
                x = (ref - d * ref.dot(d)).normalized()
                best = (off.length, run + k, math.atan2(off.dot(d.cross(x)), off.dot(x)) / math.tau)
            run += (b - a).length
        return best[1], best[2], best[0]
    return at


def cloth_coords(ob, fn, was=None):
    """Store fn(co) -> (turns a, v, turns b, d, e, f) per corner, as attributes for the fabric shaders.

    Turns count 0..1 around a body or limb. They are unwrapped inside each face, so ribs close up
    without a smeared strip at the back.
    """
    me = ob.data
    vals = [fn(q) for q in was or [v.co for v in me.vertices]]
    A, B = me.attributes.new("ca", "FLOAT_VECTOR", "CORNER"), me.attributes.new("cb", "FLOAT_VECTOR", "CORNER")
    for p in me.polygons:
        first = vals[p.vertices[0]]
        for li in p.loop_indices:
            q = list(vals[me.loops[li].vertex_index])
            for k in (0, 2):
                q[k] -= round(q[k] - first[k])
            A.data[li].vector, B.data[li].vector = q[:3], q[3:]


def sweater_coords(ob, rig):
    zc = bone(rig, "neck_01")[0].z
    was = rest_of(ob)
    low = min(q.z for q in was if abs(q.x) < .12)
    ys = [q.y for q in was if abs(q.x) < .15]
    cy = (min(ys) + max(ys)) / 2
    arms, ends = {}, {}
    on_arm = {tuple(q): w for q, w in zip(was, weights(ob, [f"{b}_{s}" for b in ("upperarm", "lowerarm", "hand") for s in "lr"]))}
    for s, sx in (("l", 1), ("r", -1)):
        arms[sx] = limb_frame([bone(rig, "upperarm_" + s)[0], bone(rig, "hand_" + s)[0]], (0, 0, 1))
        ends[sx] = max(arms[sx](q)[0] for q in was if q.x * sx > .3)

    # Follow the middle of the sleeve itself, which hangs below the arm bones.
    mids = {}
    for sx in (1, -1):
        a = bone(rig, "upperarm_" + ("l" if sx > 0 else "r"))[0]
        d = (bone(rig, "hand_" + ("l" if sx > 0 else "r"))[0] - a).normalized()
        x = (Vector((0, 0, 1)) - d * d.z).normalized()
        y = d.cross(x)
        bins = {}
        for q, w in on_arm.items():
            if q[0] * sx > .15 and w > .5:
                off = Vector(q) - a
                bins.setdefault(round(off.dot(d) / .02), []).append((off.dot(x), off.dot(y)))
        ks = sorted(k for k, q in bins.items() if len(q) > 10)
        box_ = np.array([[*np.min(bins[k], 0), *np.max(bins[k], 0)] for k in ks])
        for _ in range(5):
            box_[1:-1] = box_[1:-1] * .5 + (box_[:-2] + box_[2:]) * .25
        mids[sx] = (a, d, x, y, np.array(ks) * .02, box_)

    def round_arm(c, sx):
        """Angle around the sleeve, as if its flattened section were a circle, so ribs stay even."""
        a, d, x, y, ks, b = mids[sx]
        off = c - a
        x0, y0, x1, y1 = (float(np.interp(off.dot(d), ks, b[:, i])) for i in range(4))
        return math.atan2((off.dot(y) - (y0 + y1) / 2) / (y1 - y0), (off.dot(x) - (x0 + x1) / 2) / (x1 - x0)) / math.tau

    def at(c):
        sx = 1 if c.x > 0 else -1
        s = arms[sx](c)[0]
        turn = round_arm(c, sx)
        band = max(low + .075 - c.z, (c.z - (zc + .030)) if abs(c.x) < .11 else -1)
        arm = (on_arm[tuple(c)] - .5) * .10
        return math.atan2(c.x, -(c.y - cy)) / math.tau, c.z, turn, arm, s - (ends[sx] - .065), band
    cloth_coords(ob, at, was)


def leg_coords(ob, rig):
    legs = {sx: limb_frame([bone(rig, "thigh_" + s)[0], bone(rig, "foot_" + s)[0]], (sx, 0, 0)) for s, sx in (("l", 1), ("r", -1))}
    was = rest_of(ob)
    low = {sx: min(q.z for q in was if q.x * sx > 0) for sx in (1, -1)}
    knee = bone(rig, "calf_l")[0].z

    def at(c):
        sx = 1 if c.x > 0 else -1
        s, turn, r = legs[sx](c)
        return turn * sx, c.z, 0, c.z - low[sx], c.z - knee, abs(c.x)
    cloth_coords(ob, at, was)


KNIT, DENIM, LINEN, LEATHER, GLOVE = "knit", "denim", "linen", "leather", "glove"


def made_of(ob):
    """Leave on every corner what it is made of, for the fibres and threads that toon.wesl shows close up: in the
    alpha of its colour, by sixteenths, in the order of `Stuff` in crates/engine/src/toon.rs."""
    kinds = {KNIT: 1, DENIM: 2, LINEN: 2, LEATHER: 7}
    of = [kinds.get(m.get("fabric"), 0) for m in ob.data.materials]
    c = ob.data.color_attributes.new("made_of", "FLOAT_COLOR", "POINT")
    for v in c.data:
        v.color = (1, 1, 1, 0)
    for f in ob.data.polygons:
        for v in f.vertices:
            c.data[v].color = (1, 1, 1, of[f.material_index] / 16)
    ob.data.color_attributes.active_color = c
    ob.data.color_attributes.render_color_index = ob.data.color_attributes.find("made_of")


def fabric(m, n):
    """Weave, ribs, seams and stitching for weather_bake. Reads the attributes from cloth_coords."""
    kind = m.get("fabric")
    if not kind:
        return None
    M, S = n.math, n.step

    def attr(name):
        a, sep = n.N("ShaderNodeAttribute"), n.N("ShaderNodeSeparateXYZ")
        a.attribute_name = name
        n.L(a.outputs["Vector"], sep.inputs[0])
        return sep.outputs
    sin = lambda v, k: M("SINE", M("MULTIPLY", v, math.tau * k))
    mul, add, sub = (lambda a, b: M("MULTIPLY", a, b)), (lambda a, b: M("ADD", a, b)), (lambda a, b: M("SUBTRACT", a, b))
    near = lambda v, w: sub(1.0, S(M("ABSOLUTE", v, 0), w * .55, w))          # 1 where |v| < w
    frac = lambda v: sub(M("FRACT", v), .5)
    lerp = lambda k, a, b: add(mul(a, sub(1.0, k)), mul(b, k))
    dark = lambda t, k, c=(0, 0, 0): n.mix(k, t, (*c, 1))

    def noise(scale, vec=None, stretch=(1, 1, 1), detail=4):
        mp, tx = n.N("ShaderNodeMapping"), n.N("ShaderNodeTexNoise")
        mp.inputs["Scale"].default_value = stretch
        tx.inputs["Scale"].default_value, tx.inputs["Detail"].default_value = scale, detail
        n.L(vec or n.co, mp.inputs[0]), n.L(mp.outputs[0], tx.inputs["Vector"])
        return tx.outputs[0]
    dents = mul(n.coarse, .004)
    base = tuple(m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value)[:3]

    if kind == KNIT:
        turn, z, arm_turn = attr("ca")
        arm, cuff, band = attr("cb")
        sleeve = S(arm, -.004, .004)
        band = S(M("MAXIMUM", M("MINIMUM", cuff, arm), band), -.003, .003)
        # A whole number of ribs each way round, so they meet.
        rib = lerp(sleeve, sin(turn, 60), sin(arm_turn, 26))
        soft = S(rib, -.9, .9)
        hard = S(rib, -.35, .35)
        vees = [sin(add(up, mul(rib, .0022)), 1 / .0075) for up in (z, cuff)]
        vee = lerp(sleeve, *vees)                                 # stitches, each leaning into its rib
        body = add(mul(soft, .0026), mul(vee, .00045))
        h = lerp(band, body, add(mul(hard, .0062), .0015))
        valley = lerp(band, mul(sub(1.0, soft), .42), mul(sub(1.0, hard), .62))
        if m.get("cables"):       # two plaits down the chest and back, with a purl gutter on each side
            x = mul(sub(M("ABSOLUTE", frac(add(mul(turn, 2.0), .5)), 0), .155), .54)
            wave = mul(sin(z, 1 / .085), .0125)
            # Each strand is round, with its stitches running along it.
            strand = lambda v: M("SQRT", M("MAXIMUM", sub(1.0, M("POWER", M("DIVIDE", v, .0125), 2.0)), 0.0))
            a, b = strand(sub(x, wave)), strand(add(x, wave))
            over = S(M("SINE", mul(z, math.tau * 2 / .085), 0), -.5, .5)
            plait = M("MAXIMUM", mul(a, add(.62, mul(over, .38))), mul(b, sub(1.0, mul(over, .38))))
            on = mul(near(x, .034), mul(sub(1.0, sleeve), sub(1.0, band)))
            h = lerp(on, h, add(mul(plait, .0085), mul(sin(add(z, mul(x, .9)), 1 / .0065), .0004)))
            valley = lerp(on, valley, mul(sub(1.0, plait), .68))
        seam = near(arm, .005)                                   # where the sleeve is sewn on
        h = add(sub(h, mul(seam, .005)), add(dents, mul(n.fine, .0008)))
        # Heavy wool folds softly: round the inside of the elbow, and where it hangs over the band at the waist.
        drift = mul(sub(noise(1, stretch=(6, 6, 5), detail=1), .5), .16)
        patchy = S(noise(1, stretch=(8, 8, 14), detail=1), .38, .62)
        bow = lambda v, gap: M("ABSOLUTE", M("SINE", mul(add(v, drift), math.pi / gap)), 0)
        elbow = mul(sleeve, near(add(cuff, .20), .13))
        waist = mul(mul(sub(1.0, sleeve), sub(1.0, band)), sub(1.0, S(z, 1.00, 1.16)))
        fold = lerp(sleeve, bow(z, .062), bow(cuff, .048))
        where = mul(M("MAXIMUM", elbow, mul(waist, .8)), patchy)
        h = add(h, mul(mul(fold, where), .0095))
        crease = mul(sub(1.0, S(fold, .05, .55)), where)
        fluff = n.step(n.mid, .35, .7)
        light = tuple(min(c * 1.35 + .012, 1) for c in base)

        def color(t):
            t = n.mix(mul(fluff, .22), t, (*light, 1))
            t = n.mix(mul(band, .35), t, (*(c * .45 for c in base), 1))
            t = dark(t, M("MAXIMUM", valley, mul(seam, .5)), tuple(c * .14 for c in base))
            return dark(t, mul(crease, .45), tuple(c * .2 for c in base))
        return {"height": h, "color": color}

    if kind in (DENIM, LINEN):
        turn, z, _ = attr("ca")
        hem, knee, across = attr("cb")
        denim = kind == DENIM
        x = mul(turn, .50)                                      # metres round the leg, 0 on the outside, + to the front
        inner = mul(frac(turn), .50)                             # 0 on the inside
        fine_line = lambda v, w=.0007: near(v, w)
        side = near(sub(x, .005), .0065)                         # the outer seam, pressed open under the cloth
        crease = near(add(x, .0025), .0013)
        inseam = near(sub(inner, .006), .0075)                   # the inner one is felled and sewn twice
        dash = S(M("SINE", mul(z, math.tau / .0042), 0), -.55, -.15)
        dash_h = S(M("SINE", mul(turn, math.tau * 118), 0), -.55, -.15)
        roll = .021 if denim else .034
        fold_edge = near(sub(hem, roll + .001), .0012)
        sewn = lambda *ls: M("MAXIMUM", ls[0], sewn(*ls[1:])) if len(ls) > 1 else ls[0]
        seams = sewn(fine_line(sub(inner, .0015)), fine_line(sub(inner, .0085))) if denim else fine_line(sub(inner, .002))
        hems = fine_line(sub(hem, roll - .003)) if denim else sewn(fine_line(sub(hem, roll - .003)), fine_line(sub(hem, roll - .010)))
        thread = M("MAXIMUM", mul(seams, dash), mul(hems, dash_h))
        patch = None
        if denim:                # back pockets: a pointed patch, sewn twice round. The sweater covers their tops.
            u = M("ABSOLUTE", sub(across, .092), 0)
            sd = M("MAXIMUM", sub(u, .062), sub(add(.826, mul(u, .28)), z))
            behind = mul(sub(1.0, S(turn, -.07, -.04)), S(turn, -.44, -.42))
            patch = mul(sub(1.0, S(sd, -.0006, .0006)), behind)
            lines = sewn(fine_line(add(sd, .003)), fine_line(add(sd, .010)))
            dash_p = S(M("SINE", mul(add(z, across), math.tau / .0042), 0), -.55, -.15)
            thread = M("MAXIMUM", thread, mul(mul(lines, dash_p), behind))
        slub = noise(1, stretch=(520, 520, 42))
        broad = noise(1, stretch=(7, 7, 5), detail=3)
        twill = sin(add(z, mul(turn, .50)), 1 / .0030)
        weave = mul(twill, .00012) if denim else mul(add(sin(z, 1 / .0026), sin(turn, 190)), .00007)
        # Bunching behind and around the knee, and where the legs pile up on the boots.
        rolls = noise(1, stretch=(7, 7, 24), detail=1)
        k = M("MAXIMUM", near(knee, .14), sub(1.0, S(hem, .04, .20))) if denim else near(sub(hem, .10), .08)
        folds = mul(mul(S(rolls, .30, .75), k), .0025)
        if denim:
            # Where jeans fold because somebody wears them: round between the creases, and the creases sharp. Each is
            # (metres across the folds, how far apart, where, how deep).
            drift = mul(sub(noise(1, stretch=(7, 7, 5), detail=1), .5), .17)
            patchy = noise(1, stretch=(9, 9, 30), detail=1)          # each crease begins and ends by itself
            round_ = lambda v, gap: M("ABSOLUTE", M("SINE", mul(add(v, drift), math.pi / gap)), 0)
            facing = lambda at, w: sub(1.0, S(M("ABSOLUTE", M("ADD", frac(add(sub(turn, at), .5)), 0), 0), w * .45, w))
            behind_, front_ = facing(-.25, .30), facing(.25, .27)
            aside_ = M("ABSOLUTE", frac(add(turn, .75)), 0)                       # turns from the middle of the back
            sets = [
                # Fanning out from the crotch over the hip.
                (add(z, mul(sub(turn, .25), .30)), .052, mul(front_, mul(S(z, .74, .84), sub(1.0, S(z, .93, 1.0)))), .0050),
                # Behind the knee, meeting in the middle.
                (add(knee, mul(aside_, .16)), .040, mul(behind_, near(knee, .13)), .0090),
                # A few over the kneecap, and round both sides of it.
                (sub(knee, mul(aside_, .10)), .062, mul(front_, near(sub(knee, .02), .12)), .0036),
                # Piled up on the boots.
                (add(hem, mul(sin(add(turn, .1), 1), .012)), .040, mul(S(hem, .020, .045), sub(1.0, S(hem, .09, .22))), .0095)]
            folds, ridge, valley = 0.0, 0.0, 0.0
            for v, gap, where, deep in sets:
                where = mul(where, S(patchy, .40, .60))
                w = round_(v, gap)
                folds = add(folds, mul(mul(w, where), deep))
                ridge = M("MAXIMUM", ridge, mul(S(w, .72, 1.0), where))
                valley = M("MAXIMUM", valley, mul(sub(1.0, S(w, .02, .42)), where))
            # Long soft pulls down the thigh and the shin.
            pull = noise(1, stretch=(15, 15, 2.6), detail=1)
            folds = add(folds, mul(S(pull, .30, .72), .0070))
        hemroll = mul(S(sub(roll, hem), -.0012, .0012), .0014)
        # Heavy thread puckers the hem into slanted ropes.
        rope = mul(mul(sin(add(turn, mul(hem, 1.2)), 34), S(sub(roll, hem), 0, .004)), .0006)
        h = add(add(add(weave, folds), add(mul(slub, .0003), dents)),
                add(add(mul(side, .0016), mul(inseam, .0018)), sub(add(hemroll, mul(thread, .0006)), mul(crease, .0022))))
        if denim:
            h = add(h, add(mul(patch, .0013), rope))
        else:                    # a pressed crease down the front and the back
            h = add(h, mul(near(sub(M("ABSOLUTE", turn, 0), .25), .010), .0012))

        def color(t):
            if denim:
                front = sub(1.0, S(M("ABSOLUTE", sub(turn, .25), 0), .03, .17))
                back = sub(1.0, S(M("ABSOLUTE", add(turn, .25), 0), .03, .17))
                thigh = mul(M("MAXIMUM", front, mul(back, .7)), S(z, .30, .66))
                rub = M("MAXIMUM", mul(thigh, .34), mul(mul(front, near(knee, .10)), .36))
                worn = tuple(c * .9 + d for c, d in zip(base, (.040, .095, .215)))
                t = n.mix(mul(S(twill, -.6, .6), .16), t, (*worn, 1))
                t = n.mix(mul(S(slub, .42, .62), .16), t, (*worn, 1))
                t = n.mix(mul(rub, add(.6, mul(S(broad, .35, .65), .4))), t, (*(c * 1.15 for c in worn), 1))
                t = dark(t, mul(valley, .62), tuple(c * .22 for c in base))
                t = dark(t, mul(sub(1.0, S(pull, .30, .55)), .22), tuple(c * .4 for c in base))
                high = M("MAXIMUM", mul(ridge, .75), mul(S(sin(add(turn, mul(hem, 1.2)), 34), .2, .9), S(sub(roll, hem), 0, .004)))
                edges = M("MAXIMUM", M("MAXIMUM", near(sub(hem, .0015), .003), mul(side, .5)), M("MAXIMUM", high, mul(near(add(sd, .0065), .0065), mul(behind, .5))))
                t = n.mix(mul(edges, .50), t, (*(c * 1.1 for c in worn), 1))
                t = dark(t, mul(mul(near(sub(sd, .0012), .0016), behind), .7), tuple(c * .25 for c in base))
            else:
                t = n.mix(mul(S(slub, .42, .62), .10), t, (*(c * .72 for c in base), 1))
            t = dark(t, mul(M("MAXIMUM", crease, M("MAXIMUM", fold_edge, mul(near(add(inner, .0015), .0013), .9))), .7), tuple(c * .28 for c in base))
            return n.mix(mul(thread, .9), t, (*srgb("#a8763f" if denim else "#a5a196"), 1))
        return {"height": h, "color": color}

    if kind == LEATHER:
        toe, up, side = attr("ca")          # metres forward of the ankle, metres up, unused
        grain = add(mul(n.fine, .0007), mul(n.mid, .0012))
        cap = near(sub(toe, .100), .003)
        cap2 = near(sub(toe, .092), .0016)
        fold = mul(mul(sin(add(toe, mul(n.mid, .02)), 1 / .013), near(sub(toe, .062), .024)), mul(S(up, .045, .07), .0011))
        h = sub(add(add(grain, fold), mul(S(toe, .101, .104), .0018)), mul(M("MAXIMUM", cap, cap2), .0012))
        scuff = mul(S(n.mid, .48, .66), mul(add(S(toe, .09, .15), sub(1.0, S(up, .03, .055))), .22))
        return {"height": h, "color": lambda t: dark(n.mix(scuff, t, (*(c * 1.3 + .055 for c in base), 1)), mul(cap2, .7))}

    # Gloves: a fine pebbled grip.
    cells = n.N("ShaderNodeTexVoronoi")
    cells.feature = "DISTANCE_TO_EDGE"
    cells.inputs["Scale"].default_value = 1 / .0023
    n.L(n.co, cells.inputs["Vector"])
    pit = sub(1.0, S(cells.outputs[0], .03, .22))
    return {"height": sub(mul(n.mid, .0006), mul(pit, .00035)), "color": lambda t: dark(t, mul(pit, .6), tuple(c * .3 for c in base))}


# --- built parts: soles, laces, glove armour ----------------------------------------


def copy_weights(ob, src):
    """Give every vertex of a built part the weights of the nearest point on what it sits on."""
    from mathutils.kdtree import KDTree
    kd = KDTree(len(src.data.vertices))
    for v in src.data.vertices:
        kd.insert(v.co, v.index)
    kd.balance()
    names = {g.index: g.name for g in src.vertex_groups}
    for v in ob.data.vertices:
        i = kd.find(v.co)[1]
        for g in src.data.vertices[i].groups:
            n = names[g.group]
            vg = ob.vertex_groups.get(n) or ob.vertex_groups.new(name=n)
            vg.add([v.index], g.weight, "REPLACE")


def tree_of(ob):
    return BVHTree.FromPolygons([v.co.copy() for v in ob.data.vertices], [tuple(p.vertices) for p in ob.data.polygons])


def keep_tree(ob, mask):
    """A search tree over the faces whose vertices are all in mask."""
    return BVHTree.FromPolygons([v.co.copy() for v in ob.data.vertices], [tuple(p.vertices) for p in ob.data.polygons if all(mask[i] for i in p.vertices)])


def convex(pts):
    """Convex hull, counterclockwise."""
    pts = sorted(set((round(x, 4), round(y, 4)) for x, y in pts))
    turn = lambda o, a, b: (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    half = []
    for seq in (pts, pts[::-1]):
        h = []
        for q in seq:
            while len(h) > 1 and turn(h[-2], h[-1], q) <= 0:
                h.pop()
            h.append(q)
        half += h[:-1]
    return half


def boot_parts(boots, rig, sole_mat, edge_mat, lace_mat, metal, rungs=6):
    """A stitched rubber sole with a heel, laces and eyelets, fitted to the boots."""
    out = []
    tree = tree_of(boots)
    for s, sx in (("l", 1), ("r", -1)):
        ank = bone(rig, "foot_" + s)[0]
        vs = [v.co for v in boots.data.vertices if v.co.x * sx > 0]
        floor = min(v.z for v in vs)
        foot_ = [v for v in vs if v.z < floor + .045]
        c = sum((Vector((v.x, v.y, 0)) for v in foot_), Vector()) / len(foot_)
        ys = [v.y for v in foot_]
        y0, y1 = min(ys), max(ys)
        # The outline of the foot from above, pushed out a little and rounded into a last shape.
        hull = convex([(v.x, v.y) for v in foot_])
        outline = []
        for x, y in hull:
            d = Vector((x - c.x, y - c.y)).normalized() * .0045
            outline.append((x + d.x, y + d.y))
        for _ in range(3):       # Chaikin
            outline = [q for u, w in zip(outline, outline[1:] + outline[:1])
                       for q in ((u[0] * .75 + w[0] * .25, u[1] * .75 + w[1] * .25), (u[0] * .25 + w[0] * .75, u[1] * .25 + w[1] * .75))]
        thin = [outline[0]]
        for q in outline[1:]:
            if math.dist(q, thin[-1]) > .007:
                thin.append(q)
        outline = thin
        heel = [(x, y) for x, y in outline if y > y1 - (y1 - y0) * .30]      # facing -Y here, so the heel is at +Y
        for pts, z0, z1, mat, bev in ((outline, .010, .030, sole_mat, .003), (outline, .030, .0365, edge_mat, .002), (heel, .0, .012, sole_mat, .002)):
            o = plate("sole", pts, z1 - z0, mat, Matrix.Translation((0, 0, floor - .004 + (z0 + z1) / 2)), bev)
            copy_weights(o, boots)
            out.append(o)
        fore = [(x, y) for x, y in outline if y < y0 + (y1 - y0) * .55]
        o = plate("sole", fore, .010, sole_mat, Matrix.Translation((0, 0, floor + .002)), .002)
        copy_weights(o, boots)
        out.append(o)
        # Laces: crosses over the instep and up the shaft.
        rung = []
        for i in range(rungs):      # the rest are hidden by long trousers
            t = i / 5
            z = floor + .075 + .105 * t
            hits = []
            for q in (-1, 1):
                a = Vector((ank.x + q * .019, y0 - .1, z))
                h = tree.ray_cast(a, Vector((0, 1, 0)))
                hits.append((h[0] + Vector((0, -.003, .001))) if h[0] else None)
            if None not in hits:
                rung.append(hits)
        for a, b in zip(rung, rung[1:]):
            for u, w in ((a[0], b[1]), (a[1], b[0])):
                mid = (u + w) / 2 + Vector((0, -.004, .003))
                o = cable("lace", [u, mid, w], .0026, lace_mat, sides=1, steps=3)
                copy_weights(o, boots)
                out.append(o)
        for pair in rung:
            for h in pair:
                o = rod("eyelet", h, h + Vector((0, -.002, .001)), .0040, metal, segs=8)
                copy_weights(o, boots)
                out.append(o)
    return out


def boot_coords(boots, rig):
    ank = bone(rig, "foot_l")[0]
    floor = min(v.co.z for v in boots.data.vertices)
    cloth_coords(boots, lambda c: (ank.y - c.y, c.z - floor, 0, 0, 0, 0))


def glove_parts(gloves, rig, plate_mat, steel, glow):
    """Armour on the knuckles and the back of the hand, with lit channels feeding a disc."""
    # The glove mesh stops on the palm. Continue it under the strap into the sleeve.
    bm = edit(gloves)
    for lp in loops(bm):
        c = centre(lp)
        s = "l" if c.x > 0 else "r"
        wrist = bone(rig, "hand_" + s)[0]
        d = (bone(rig, "lowerarm_" + s)[0] - wrist).normalized()
        lip = ringed(bm, lp, d, [((wrist - c).dot(d), -.027), ((wrist - c).dot(d) + .040, -.028)], axis=wrist, soft=1)
        for v in {v for e in lip for v in e.verts}:
            w = v[bm.verts.layers.deform.active]
            w.clear()
            w[gloves.vertex_groups["lowerarm_" + s].index] = 1
    bm.to_mesh(gloves.data)
    bm.free()
    tree, out = tree_of(gloves), []
    for s in "lr":
        H = "hand_" + s
        wrist, mid1 = bone(rig, H)[0], bone(rig, "middle_01_" + s)[0]
        i, p = bone(rig, "index_01_" + s)[0], bone(rig, "pinky_01_" + s)[0]
        fwd = (mid1 - wrist).normalized()
        n = fwd.cross(p - i).normalized()
        if n.z < 0:
            n = -n
        across = n.cross(fwd).normalized()

        def on(q, lift):
            h = tree.ray_cast(q + n * .1, -n)
            return (h[0] if h[0] else q) + n * lift
        mid = wrist.lerp(mid1, .56)
        c = on(mid, 0)
        L = (mid1 - wrist).length
        # The shell on the back of the hand.
        out.append(plate("shell", [(-.030, -.036), (.030, -.036), (.036, .010), (.028, .030), (-.028, .030), (-.036, .010)], .012, plate_mat,
                         Matrix.Translation(c + n * .0035) @ Matrix((across, fwd, n)).transposed().to_4x4(), .004, bone=H))
        out.append(rod("rim", c, c + n * .0125, .0225, steel, segs=28, bevel=.002, bone=H))
        out.append(rod("pad", c, c + n * .0142, .0165, glow, segs=28, bone=H))
        for f in ("index", "middle", "ring", "pinky"):
            a, b = bone(rig, f"{f}_01_" + s)[0], bone(rig, f"{f}_02_" + s)[0]
            d = (b - a).normalized()
            x = d.cross(n).normalized()
            k = .85 if f == "pinky" else 1
            nn = x.cross(d).normalized()
            if nn.dot(n) < 0:
                nn = -nn
            # A knuckle guard, and a smaller plate on the finger behind it.
            q = on(a, 0)
            face = Matrix((d.cross(nn), d, nn)).transposed().to_4x4()
            out.append(plate("knuckle", [(-.0085 * k, -.010), (0, -.0135), (.0085 * k, -.010), (.0092 * k, .006), (.004, .0125), (-.004, .0125), (-.0092 * k, .006)], .016, plate_mat,
                             Matrix.Translation(q) @ face, .0036, bone=f"{f}_01_" + s))
            r_ = on(a.lerp(b, .62), 0)
            out.append(plate("fingerplate", [(-.0075 * k, -.011), (.0075 * k, -.011), (.0062 * k, .011), (-.0062 * k, .011)], .007, plate_mat,
                             Matrix.Translation(r_) @ face, .002, bone=f"{f}_01_" + s))
            # The channel from the disc to this knuckle.
            start = c + (q - c).normalized() * .021
            out.append(cable("channel", [start + n * .0065, on(start.lerp(q, .5), .0062), q + (c - q).normalized() * .010 + n * .006], 
                             .0024, glow, bone=H, sides=2, steps=5))
        # A strap round the wrist, lit on the back.
        ring = []
        w = wrist.lerp(mid1, .02)
        for k in range(21):
            a = math.tau * k / 20
            d = across * math.cos(a) + n * math.sin(a)
            hit = tree.ray_cast(w, d)[0]
            ring.append(hit + d * .0025)
        out.append(cable("strap", ring, .0062, plate_mat, bone=H, sides=2, steps=2))
        out.append(cable("light", [q + (q - w).normalized() * .0055 for q in ring[2:9]], .0030, glow, bone=H, sides=2, steps=2))
    return out


def test_poses(name, rig, height):
    """High kick, crouch and an arm overhead: the strongest bends the game asks for."""
    def clear():
        for pb in rig.pose.bones:
            pb.matrix_basis = Matrix()
        rig.location.z = 0
        bpy.context.view_layer.update()
    clear()
    aim(rig, "thigh_r", (.05, 1, .25)), aim(rig, "calf_r", (.02, 1, .15)), aim(rig, "thigh_l", (-.1, -.1, -1)), aim(rig, "calf_l", (-.05, -.3, -1))
    aim(rig, "upperarm_l", (-.3, .1, 1)), aim(rig, "lowerarm_l", (-.05, .1, 1)), aim(rig, "upperarm_r", (.6, -.5, -.7)), aim(rig, "lowerarm_r", (.2, .8, .1))
    aim(rig, "spine_01", (0, -.25, 1))
    heel, toe = bone(rig, "foot_l")
    aim(rig, "foot_l", toe - heel)
    ground(rig)
    shot(f"{name}_kick", (4.2, 2.2, 1.3), (0, .25, height * .52), 52, (1000, 1000))
    clear()
    for s, k in (("l", -1), ("r", 1)):
        aim(rig, "thigh_" + s, (k * .45, .95, -.10)), aim(rig, "calf_" + s, (k * .1, -.65, -1)), aim(rig, "foot_" + s, (0, 1, -.35))
        aim(rig, "upperarm_" + s, (k * .5, .5, -.6)), aim(rig, "lowerarm_" + s, (-k * .4, .8, .9))
    aim(rig, "spine_01", (0, .5, 1)), aim(rig, "head", (0, .1, 1))
    ground(rig)
    shot(f"{name}_crouch", (3.4, 3.0, 1.2), (0, .1, .75), 55, (1000, 1000))
    clear()


def shape_trousers(ob, rig, cut=None, fit=0.006, flare=0.0):
    bm = edit(ob)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    # The waistband is always hidden, and would only make lumps under the sweater.
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, bone(rig, "pelvis")[0].z + .055),
                           plane_no=(0, 0, 1), clear_outer=True)
    if not cut:
        for lp in [l for l in loops(bm) if len(l) >= 8 and centre(l).z < .3]:
            c = centre(lp)
            trim(bm, lp, .03, .13)
        for lp in [l for l in loops(bm) if len(l) >= 8 and centre(l).z < .3]:
            ringed(bm, lp, (0, 0, -1), [(.012, 1.01), (.025, 1.02), (.036, 1.02), (.047, 1.02)])
    if cut:
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, cut),
                               plane_no=(0, 0, 1), clear_inner=True)
    top = max(v.co.z for v in bm.verts)
    low = min(v.co.z for v in bm.verts)
    loosen(bm, lambda c: fit + flare * max(0, min(1, (top - .16 - c.z) / (top - .16 - low))))
    for lp in loops(bm):
        if len(lp) < 8:
            bmesh.ops.holes_fill(bm, edges=lp, sides=8)
    commit(ob, bm)
    subdivide(ob)
    remember(ob)


# --- heads -------------------------------------------------------------------

def blank_head(body, rig, mat, face_name="face"):
    """A smooth head with no features, carrying the real face as a morph target.

    The skull is sampled as a radius per direction. Low-pass filtering those radii removes the
    features but keeps the head's own proportions, so blank and real line up exactly.
    """
    me = body.data
    head = weights(body, ["head"])
    eyes = weights(body, ["helper-l-eye", "helper-r-eye"])
    is_body = weights(body, ["body"]) > .5
    neck = weights(body, ["neck_01"])
    ok = ((head + neck > .6) & is_body) | (eyes > .5)
    co = [v.co.copy() for v in me.vertices]
    faces = [tuple(p.vertices) for p in me.polygons if all(ok[i] for i in p.vertices)]
    tree = BVHTree.FromPolygons(co, faces)
    hv = np.array([co[i] for i in np.nonzero((head > .9) & is_body)[0]])
    lo, hi = hv.min(0), hv.max(0)
    c = Vector((0, (lo[1] + hi[1]) / 2 + .008, hi[2] - (hi[2] - lo[2]) * .47))
    NU, NV = 96, 68
    dirs = np.zeros((NV, NU, 3))
    R = np.full((NV, NU), np.nan)
    for j in range(NV):
        th = math.pi * (j + .5) / NV
        for i in range(NU):
            ph = 2 * math.pi * i / NU
            d = Vector((math.sin(th) * math.sin(ph), -math.sin(th) * math.cos(ph), math.cos(th)))
            dirs[j, i] = d
            hit = tree.ray_cast(c + d * .4, -d, .4)
            if hit[0] is not None and d.z > -.80:
                R[j, i] = (hit[0] - c).length
    for j in range(NV):          # below the jaw there is only neck: carry the last good ring down
        bad = np.isnan(R[j])
        R[j, bad] = np.nanmean(R[j]) if (~bad).any() else np.nan
        if np.isnan(R[j]).all():
            R[j] = R[j - 1]
    st = np.sin(math.pi * (np.arange(NV) + .5) / NV)[:, None]

    def blur(r, sweeps):
        r = r.copy()
        for _ in range(sweeps):
            up = np.vstack([np.roll(r[:1], NU // 2, 1), r[:-1]])
            dn = np.vstack([r[1:], np.roll(r[-1:], NU // 2, 1)])
            r = r * .5 + (up + dn) * .125 + (np.roll(r, 1, 1) + np.roll(r, -1, 1)) * .125
            for j in list(range(5)) + list(range(NV - 5, NV)):   # poles are oversampled
                r[j] = r[j] * .5 + r[j].mean() * .5
        return r
    face = R
    # Ears are narrow and tall: cap them before the wide blur so they leave no bulge.
    capped = np.minimum(R, blur(R, 44) + .001)
    blank = blur(capped, 125)
    # Its outline is an egg: the hull of the skull alone, so no dip at the eyes and no chin on a stalk.
    skull = BVHTree.FromPolygons(co, [f for f in faces if all(head[i] > .5 for i in f)])
    bm = bmesh.new()
    for j in range(NV):
        for i in range(NU):
            d = Vector(dirs[j, i])
            hit = skull.ray_cast(c + d * .4, -d, .4)[0]
            if hit is not None:
                bm.verts.new(c + d * min((hit - c).length, blank[j, i] + .003))
    bmesh.ops.convex_hull(bm, input=bm.verts)
    egg = BVHTree.FromBMesh(bm)
    bm.free()
    shell = np.array([[(egg.ray_cast(c, Vector(dirs[j, i]))[0] - c).length for i in range(NU)] for j in range(NV)])
    blank = blur(shell * .9 + np.minimum(blank, shell) * .1, 26)
    # A little fullness down the front, or the profile is a straight line from brow to chin.
    th = math.pi * (np.arange(NV) + .5) / NV
    front = np.clip(np.cos(2 * math.pi * np.arange(NU) / NU), 0, 1)[None, :] ** 2
    blank += .0055 * front * np.exp(-((th - 1.62) / .42) ** 2)[:, None]
    # Bring back a trace of the brow, cheekbones and jaw: a face under the surface, not on it.
    planes = blur(capped, 18) - blank
    facing = np.clip(np.cos(2 * math.pi * np.arange(NU) / NU) * 1.6 + .1, 0, 1)[None, :]
    blank += blur(np.clip(planes * .55, -.0012, .0040) * facing, 4)
    blank *= 1.012

    def coords(r):
        pts = np.array(c)[None, None, :] + dirs * r[:, :, None]
        top, bot = pts[0].mean(0), pts[-1].mean(0)
        return np.vstack([pts.reshape(-1, 3), top[None], bot[None]])
    fs = [(j * NU + i, (j + 1) * NU + i, (j + 1) * NU + (i + 1) % NU, j * NU + (i + 1) % NU)
          for j in range(NV - 1) for i in range(NU)]
    T_, B_ = NU * NV, NU * NV + 1
    fs += [(T_, i, (i + 1) % NU) for i in range(NU)]
    fs += [(B_, (NV - 1) * NU + (i + 1) % NU, (NV - 1) * NU + i) for i in range(NU)]
    m = bpy.data.meshes.new("head")
    m.from_pydata(coords(blank).tolist(), [], fs)
    ob = bpy.data.objects.new("head", m)
    bpy.context.collection.objects.link(ob)
    m.materials.append(mat)
    m.polygons.foreach_set("use_smooth", [True] * len(m.polygons))
    ob.vertex_groups.new(name="head").add(range(len(m.vertices)), 1, "REPLACE")
    ob.shape_key_add(name="Basis")
    k = ob.shape_key_add(name=face_name)
    k.data.foreach_set("co", coords(face).ravel())
    k.value = 0
    return ob


def tint_image(src, name, fn, size=None, jpeg=True):
    """Load an image, run fn over its linear-ish 0..1 RGBA array, pack the result."""
    im = bpy.data.images.load(src)
    if size and max(im.size) > size:
        k = size / max(im.size)
        im.scale(int(im.size[0] * k), int(im.size[1] * k))
    a = np.empty(len(im.pixels), np.float32)
    im.pixels.foreach_get(a)
    a = fn(a.reshape(-1, 4)).clip(0, 1)
    out = bpy.data.images.new(name, im.size[0], im.size[1], alpha=not jpeg)
    out.pixels.foreach_set(a.astype(np.float32).ravel())
    out.file_format = "JPEG" if jpeg else "PNG"
    out.pack()
    return out


def image_mat(name, color, normal=None, rough=0.55, cutout=False):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    b = nt.nodes["Principled BSDF"]
    b.inputs["Roughness"].default_value = rough
    t = nt.nodes.new("ShaderNodeTexImage")
    t.image = color
    nt.links.new(t.outputs[0], b.inputs["Base Color"])
    if normal:
        n, nm = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeNormalMap")
        n.image = normal
        normal.colorspace_settings.name = "Non-Color"
        nt.links.new(n.outputs[0], nm.inputs[1])
        nt.links.new(nm.outputs[0], b.inputs["Normal"])
    if cutout:
        g = nt.nodes.new("ShaderNodeMath")
        g.operation = "GREATER_THAN"
        g.inputs[1].default_value = 0.45
        nt.links.new(t.outputs[1], g.inputs[0])
        nt.links.new(g.outputs[0], b.inputs["Alpha"])
    m.use_backface_culling = not cutout
    return m


# --- finishing ---------------------------------------------------------------

def add_chain(rig, name, parent, points):
    """Bones name_1, name_2 ... from point to point. The last one only marks the end.
    `crates/game/src/soft.rs` swings them."""
    activate(rig)
    bpy.ops.object.mode_set(mode="EDIT")
    up = rig.data.edit_bones[parent]
    points = [rig.matrix_world.inverted() @ Vector(p) for p in points]
    points.append(points[-1] * 1.25 - points[-2] * .25)
    for i, (a, b) in enumerate(zip(points, points[1:])):
        e = rig.data.edit_bones.new(f"{name}_{i + 1}")
        e.head, e.tail, e.parent = a, b, up
        up = e
    bpy.ops.object.mode_set(mode="OBJECT")


def reweigh(ob, own):
    """own[i] = {bone: weight}: what these vertices take from new bones. The rest stays as it was."""
    for v in ob.data.vertices:
        if not own[v.index]:
            continue
        left = 1 - sum(own[v.index].values())
        for g in v.groups:
            g.weight *= left
    for i, w in enumerate(own):
        for n, a in w.items():
            if a > .003:
                (ob.vertex_groups.get(n) or ob.vertex_groups.new(name=n)).add([i], a, "REPLACE")


def ease(v, a, b):
    t = max(0, min(1, (v - a) / (b - a)))
    return t * t * (3 - 2 * t)


def skirt(top, rig, n=24):
    """Hang the sweater below the waist on chains of its own, so a knee can lift it."""
    arms = weights(top, [g.name for g in top.vertex_groups if any(k in g.name for k in ("arm", "hand", "0")) and "spine" not in g.name])
    co = np.array([top.matrix_world @ v.co for v in top.data.vertices])
    trunk = (arms < .3) & (abs(co[:, 0]) < .32)
    low = co[trunk][:, 2].min()
    rows = [low + .27, low + .195, low + .130, low + .066, low + .004]
    belt = rows[0]
    ring = co[trunk & (co[:, 2] < belt)]
    cy = (ring[:, 1].min() + ring[:, 1].max()) / 2
    turn = np.arctan2(co[:, 0], co[:, 1] - cy)
    away = np.hypot(co[:, 0], co[:, 1] - cy)

    def at(i, z):
        a = i / n * 2 * math.pi
        off = abs((turn - a + math.pi) % (2 * math.pi) - math.pi)
        r = np.quantile(away[trunk & (off < .18) & (abs(co[:, 2] - z) < .02)], .7)
        return Vector((math.sin(a) * r, cy + math.cos(a) * r, z))
    for i in range(n):
        add_chain(rig, f"skirt_{i}", "pelvis", [at(i, z) for z in rows])
    own = []
    for i, c in enumerate(co):
        t = ease(belt - c[2], -.01, .07) if trunk[i] else 0
        if t <= 0:
            own.append({})
            continue
        a = (turn[i] / (2 * math.pi) % 1) * n
        k = a - int(a)
        d1, d2, d3 = (ease(z - c[2], -.032, .032) for z in rows[1:4])
        # Four bones to a point: the row with least to say there gives way.
        own.append({f"skirt_{int(a + side) % n}_{j}": t * x * y
                    for side, x in ((0, 1 - k), (1, k)) for j, y in ((1, 1 - d1), (2, d1 * (1 - d2)), (3, d2 * (1 - d3)), (4, d3)) if y > .003})
    reweigh(top, own)


def swing(hair, strands, paths, rig, n=11):
    """Give the ends of the locks, gathered into bunches, a bone each."""
    data = np.array([d.vector for d in hair.data.attributes["lock"].data])
    co = np.array([hair.matrix_world @ v.co for v in hair.data.vertices])
    u, lock = data[:, 0], data[:, 1].astype(int)
    ks = [k for k in range(lock.max() + 1) if data[lock == k][0, 2] > .045]
    tips = np.array([co[(lock == k) & (u > .9)].mean(0) for k in ks])
    seeds = [int(tips[:, 2].argmin())]
    while len(seeds) < min(n, len(ks)):
        seeds.append(int(np.min([np.linalg.norm(tips - tips[s], axis=1) for s in seeds], axis=0).argmax()))
    mids = tips[seeds]
    for _ in range(12):
        near = np.linalg.norm(tips[:, None] - mids[None], axis=2).argmin(1)
        mids = np.array([tips[near == g].mean(0) if (near == g).any() else mids[g] for g in range(len(mids))])
    group = dict(zip(ks, near))
    of = np.array([group.get(k, -1) for k in lock])
    for g in range(len(mids)):
        if (of == g).any():
            root = co[(of == g) & (abs(u - .30) < .12)].mean(0)
            add_chain(rig, f"hair_{g}", "head", [root, co[(of == g) & (u > .9)].mean(0)])
    # The three vertices across a ribbon must follow the same lock, even where two locks cross.
    def bind(ob, samples):
        ob.vertex_groups.clear()
        head = ob.vertex_groups.new(name="head")
        bones = {g: ob.vertex_groups.new(name=f"hair_{g}_1") for g in set(near)}
        for indices, k, t in samples:
            w = .95 * ease(t, .25, .85) if k in group else 0
            head.add(indices, 1 - w, "REPLACE")
            if w:
                bones[group[k]].add(indices, w, "REPLACE")

    def ribbons():
        i = 0
        for path, k, a, b in paths:
            for t in np.linspace(a, b, len(path[0])):
                yield range(i, i + 3), k, t
                i += 3
        assert i == len(strands.data.vertices)

    bind(hair, (([i], k, t) for i, (k, t) in enumerate(zip(lock, u))))
    bind(strands, ribbons())
    print("LOCKS", len(ks), "in", len(mids))


def finish(name, rig, parts):
    """Drop leftovers, clean weights, face +Y, export."""
    names = {b.name for b in rig.data.bones}
    for ob in [o for o in bpy.data.objects if o not in parts and o is not rig]:
        bpy.data.objects.remove(ob)
    for ob in parts:
        for m in [m for m in ob.modifiers]:
            ob.modifiers.remove(m)
        for g in [g for g in ob.vertex_groups if g.name not in names]:
            ob.vertex_groups.remove(g)
        for k in list(ob.keys()):
            del ob[k]
        activate(ob)
        bpy.ops.object.vertex_group_limit_total(limit=4)
        bpy.ops.object.vertex_group_normalize_all(lock_active=False)
        ob.parent = None
    for k in list(rig.keys()):
        del rig[k]
    bpy.ops.object.select_all(action="DESELECT")
    for ob in [rig] + parts:
        ob.select_set(True)
        ob.matrix_world = Matrix.Rotation(math.pi, 4, "Z") @ ob.matrix_world
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    rig.name = rig.data.name = name
    for ob in parts:
        skin(ob, rig)
    export(name, [rig], tint=True)


def aim(rig, name, direction, roll=0):
    """Point a posed bone along a world direction."""
    bpy.context.view_layer.update()
    pb = rig.pose.bones[name]
    cur = (pb.tail - pb.head).normalized()
    q = cur.rotation_difference(Vector(direction).normalized())
    m = Matrix.Translation(pb.head) @ q.to_matrix().to_4x4() @ Matrix.Rotation(roll, 4, cur) @ Matrix.Translation(-pb.head) @ pb.matrix
    pb.matrix = m


def stance(rig, fists=True):
    """A guard pose, only to check how everything deforms."""
    rest = {s: rig.data.bones["foot_" + s].tail_local - rig.data.bones["foot_" + s].head_local for s in "lr"}
    aim(rig, "spine_01", (0, .10, 1)), aim(rig, "spine_03", (0, .22, 1)), aim(rig, "neck_01", (0, .16, 1)), aim(rig, "head", (0, .02, 1))
    # The rig keeps mannequin names: after facing +Y, _l is at -X.
    aim(rig, "thigh_l", (-.22, .42, -1)), aim(rig, "calf_l", (-.08, -.20, -1)), aim(rig, "foot_l", rest["l"])
    aim(rig, "thigh_r", (.26, -.10, -1)), aim(rig, "calf_r", (.10, -.55, -1)), aim(rig, "foot_r", rest["r"])
    aim(rig, "upperarm_l", (-.35, .55, -.85)), aim(rig, "lowerarm_l", (.28, .75, .72)), aim(rig, "hand_l", (.22, .75, .55))
    aim(rig, "upperarm_r", (.42, .12, -1)), aim(rig, "lowerarm_r", (-.42, .72, .85)), aim(rig, "hand_r", (-.35, .75, .6))
    if fists:
        for s in "lr":
            k = 1 if s == "l" else -1
            for i, a in ((1, 25), (2, 35), (3, 50)):
                pb = rig.pose.bones[f"thumb_0{i}_{s}"]
                pb.rotation_mode = "XYZ"
                pb.rotation_euler = (math.radians(a), 0, 0)
            for f in ("index", "middle", "ring", "pinky"):
                for i, a in ((1, 70), (2, 85), (3, 55)):
                    pb = rig.pose.bones[f"{f}_0{i}_{s}"]
                    pb.rotation_mode = "XYZ"
                    pb.rotation_euler = (math.radians(a), 0, 0)
    ground(rig)


def ground(rig):
    bpy.context.view_layer.update()
    clothes = bpy.data.objects["clothes"].evaluated_get(bpy.context.evaluated_depsgraph_get())
    rig.location.z -= min((clothes.matrix_world @ v.co).z for v in clothes.data.vertices)


def shots(name, rig, height, extra=()):
    studio()
    ground(rig)
    key_lights(1.25)
    shot(f"{name}_front", (1.15, 5.2, 1.45), (0, 0, height * .5), 68)
    shot(f"{name}_back", (-1.6, -5.0, 1.6), (0, 0, height * .5), 68)
    for fn in extra:
        fn()
    stance(rig)
    shot(f"{name}_stance", (2.7, 4.4, 1.3), (0, .1, height * .47), 66)


# --- the third ----------------------------------------------------------------------

def third():
    body, rig = make_body({"gender": 1.0, "age": .5, "muscle": .60, "weight": .38, "proportions": .8, "height": .62})
    porcelain = material("third_skin", "#e9e8e6", 0.36)
    porcelain["wear"], porcelain["grime"] = 0.0, 0.0
    trousers = wear(body, "x_pants01/clothes/toigo_wool_pants/toigo_wool_pants.mhclo")
    boots = wear(body, "x_shoes01/clothes/toigo_ankle_boots_male/toigo_ankle_boots_male.mhclo")
    gloves = wear(body, "x_gloves01/clothes/toigo_gloves_short/toigo_gloves_short.mhclo")
    top = sweater(body, rig, collar=STAND, hem=.115, fit=(.011, .027))
    TargetService.bake_targets(body)
    shape_trousers(trousers, rig, fit=.004, flare=.001)
    head = blank_head(body, rig, porcelain)

    collider = body
    for m in list(body.modifiers):
        if m.type == "MASK" and m.name != "Hide helpers":
            body.modifiers.remove(m)
    zc = bone(rig, "neck_01")[0].z
    zs = bone(rig, "upperarm_l")[0].z
    drape(trousers, [collider, boots], lambda c: 1 if c.z > .98 else 0, slack=.02, gap=.003, frames=26)
    drape(top, [collider, trousers], sweater_pin(top, rig), slack=.06)
    drape_fix(body, top, trousers, rig, smooth_legs=3)
    tuck(trousers, top, rig)

    subdivide(boots)
    set_material(top, cloth_mat("third_sweater", "#333f94", .92, fabric=KNIT, cables=1))
    set_material(trousers, cloth_mat("third_trousers", "#143c7a", .86, fabric=DENIM))
    set_material(boots, cloth_mat("third_boots", "#2a3050", .48, .7, fabric=LEATHER))
    for o in (top, trousers):
        turn_in(o)
    sweater_coords(top, rig), leg_coords(trousers, rig), boot_coords(boots, rig)
    skirt(top, rig)
    clothes = join([top, trousers, boots, roll_collar(top, body, rig, bpy.data.materials["third_sweater"], height=.078, flare=.013)] + boot_parts(boots, rig, cloth_mat("sole", "#17171a", .8, .8), cloth_mat("welt", "#3c4054", .75, .8),
                                                       cloth_mat("lace", "#a4a8b8", .9, .5), material("eyelet", "#5b5e62", .35, 1.0), rungs=3), "clothes")
    made_of(clothes)
    weather_bake(clothes, 4096, noise_scale=9, detail=fabric, orm_size=2048)

    # Gloves are a separate node: the second gives them to the third later in the story.
    set_material(gloves, cloth_mat("glove", "#1c1e25", .7, .35, fabric=GLOVE))
    armour = material("glove_armour", "#59616d", .34, .55)
    gparts = [gloves] + glove_parts(gloves, rig, armour, material("glove_rim", "#a3abb4", .25, 1.0), material("glove_energy", "#2a7bff", .3, emit=5))
    gloves = join(gparts, "gloves")
    weather_bake(gloves, 2048, wear_width=.0025, noise_scale=30, detail=fabric)
    gloves.name = gloves.data.name = "gloves"

    w = weights(body, ["hand_l", "hand_r"] + [f"{f}_0{i}_{s}" for f in ("thumb", "index", "middle", "ring", "pinky") for i in (1, 2, 3) for s in "lr"])
    fore = weights(body, ["lowerarm_l", "lowerarm_r"])
    nk = weights(body, ["neck_01"])
    zz = np.array([v.co.z for v in body.data.vertices])
    is_body = weights(body, ["body"]) > .5
    chin = bone(rig, "head")[0].z
    sink(body, lambda c: 1 if abs(c.x) < .1 else 0, .010)
    neck = body.copy()
    neck.data = body.data.copy()
    bpy.context.collection.objects.link(neck)
    keep_faces(body, is_body & (w > .02) & (w + fore > .9))
    xx = np.array([abs(v.co.x) for v in neck.data.vertices])
    keep_faces(neck, is_body & (nk > .3) & (zz < throat(rig) + .03) & (xx < .08))
    # hands and gloves are two nodes: show one or the other.
    for ob, name in ((body, "hands"), (neck, "neck")):
        set_material(ob, porcelain)
        ob.name = ob.data.name = name
        while ob.data.uv_layers:
            ob.data.uv_layers.remove(ob.data.uv_layers[0])
    finish("third", rig, [head, neck, body, clothes, gloves])
    body.hide_render = True

    def face_shots():
        z = chin + .06
        shot("third_head_blank", (.35, 1.25, z + .02), (0, .02, z - .03), 75, (900, 900))
        head.data.shape_keys.key_blocks["face"].value = 1
        shot("third_head_real", (.35, 1.25, z + .02), (0, .02, z - .03), 75, (900, 900))
        head.data.shape_keys.key_blocks["face"].value = 0
        h = bone(rig, "middle_01_l")[0]
        shot("third_gloves", (h.x - .35, h.y + .45, h.z + .5), h, 60, (900, 900))
        shot("third_head_side", (1.25, .30, z + .02), (0, .02, z - .03), 75, (900, 900))
        shot("third_boots", (.75, 1.15, .42), (0, .03, .16), 55, (900, 900))
        shot("third_sweater", (.5, 1.9, 1.45), (0, 0, 1.22), 62, (900, 900))
    shots("third", rig, 1.88, [face_shots])
    test_poses("third", rig, 1.88)


# --- the second ----------------------------------------------------------------------

def picture(name, a, data=False):
    """A numpy array (rows from the bottom, RGB 0..1) as a packed image."""
    im = bpy.data.images.new(name, a.shape[1], a.shape[0], alpha=False)
    if data:
        im.colorspace_settings.name = "Non-Color"
    im.pixels.foreach_set(np.dstack([a.clip(0, 1), np.ones(a.shape[:2])]).astype(np.float32).ravel())
    im.file_format = "JPEG"
    im.pack()
    return im


EYE_SPAN = 75      # degrees from the pupil to the edge of the eye's picture


def eye_picture(iris, size=512):
    """An eye seen from the front: white with veins toward the corners, a fibrous iris with a dark rim, the pupil,
    shade from the upper lid, and the window it reflects."""
    rng = np.random.default_rng(3)
    y, x = np.mgrid[0:size, 0:size] / (size - 1) * 2 - 1
    deg, ang = np.hypot(x, y) * EYE_SPAN, np.arctan2(y, x)
    st = lambda v, lo, hi: (lambda t: t * t * (3 - 2 * t))(np.clip((v - lo) / (hi - lo), 0, 1))
    mix = lambda a, b, k: a + (np.asarray(b) - a) * k[..., None]
    img = np.ones((size, size, 3)) * (.86, .845, .83)
    img = mix(img, (.74, .55, .50), st(deg, 34, 68) * .75)
    for _ in range(46):          # veins
        a0, wob = rng.uniform(0, math.tau), rng.uniform(-.35, .35)
        path = np.abs(np.angle(np.exp(1j * (ang - a0 - wob * np.sin(deg * .16 + a0 * 5) * .25)))) * deg
        img = mix(img, (.70, .30, .27), (1 - st(path, .1, .6)) * st(deg, 33, 58) * rng.uniform(.15, .5))
    c = np.array(iris)
    fib = np.zeros_like(ang)
    for k, w in ((23, .30), (41, .28), (67, .24), (103, .18)):
        fib += w * np.sin(ang * k + rng.uniform(0, 6) + np.sin(deg * .5 + k) * .8)
    r = np.clip((deg - 9) / 17, 0, 1)
    ir = c[None, None] * (.80 + .42 * fib[..., None] * .8) + (np.array((.20, .17, .10)) * ((1 - st(r, .05, .45)) * .55)[..., None])
    ir = ir * (1.0 - .72 * st(r, .72, 1.0))[..., None]
    ir = ir * (1 + .45 * st(-y * EYE_SPAN, 4, 20) * st(r, .1, .4))[..., None]      # light gathers opposite the window
    img = mix(img, (0, 0, 0), np.zeros_like(deg))
    k = (1 - st(deg, 25.5, 27.5))[..., None]
    img = img * (1 - k) + ir * k
    img = mix(img, (.012, .012, .015), 1 - st(deg, 9.2, 10.6))
    img = img * (1 - .50 * st(y * EYE_SPAN, 7, 30))[..., None]
    # The window, and a faint second glint below. It is painted, so it is there in any light.
    gx, gy = x * EYE_SPAN + 8.5, y * EYE_SPAN - 1.5
    img = mix(img, (1, 1, 1), (1 - st(np.maximum(np.abs(gx) / 3.6, np.abs(gy) / 4.4), .75, 1.0)) * .95)
    img = mix(img, (.9, .95, 1), (1 - st(np.hypot(x * EYE_SPAN - 9, y * EYE_SPAN + 10), .8, 3.0)) * .35)
    return picture("second_eye_color", img)


def eyeball(body, side, mat):
    w = weights(body, [f"helper-{side}-eye"]) > .5
    pts = np.array([body.data.vertices[i].co for i in np.nonzero(w)[0]])
    c = Vector((pts.max(0) + pts.min(0)) / 2)
    r = float((pts.max(0) - pts.min(0)).max() / 2)
    rings, n = [0, 6, 12, 18, 23, 27, 31, 38, 50, 65, 85, 110], 36
    V, F, U = [], [], []
    for a in rings:
        t = math.radians(a)
        k = r * (1 + .045 * max(0, 1 - (a / 30) ** 2))         # the cornea stands a little proud
        for i in range(n):
            q = math.tau * i / n
            V.append(c + k * Vector((math.sin(t) * math.cos(q), -math.cos(t), math.sin(t) * math.sin(q))))
            m_ = min(a / EYE_SPAN, 1) * .499
            U.append((.5 + m_ * math.cos(q), .5 + m_ * math.sin(q)))
    for j in range(len(rings) - 1):
        for i in range(n):
            i2 = (i + 1) % n
            F.append((j * n + i, (j + 1) * n + i, (j + 1) * n + i2, j * n + i2) if j else (i2, n + i, n + i2))
    ob = new_mesh("eye", V, F, mat)
    uv = ob.data.uv_layers.new(name="UVMap")
    for l in ob.data.loops:
        uv.data[l.index].uv = U[l.vertex_index]
    bm = edit(ob)
    bm.normal_update()
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if f.normal.dot(f.calc_center_median() - c) < 0])
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(ob.data)
    bm.free()
    return ob, c, r


def lashes(body, side, c, mat):
    """Single lashes along both lids, from the strips the base mesh keeps for them, and the dark line they grow from."""
    import random
    rnd = random.Random(9)
    strips = []
    for k in (1, 2):
        ids = np.nonzero(weights(body, [f"helper-{side}-eyelashes-{k}"]) > .5)[0]
        strips.append(np.array([body.data.vertices[i].co for i in ids]))
    strips.sort(key=lambda p: -p[:, 2].mean())
    V, F = [], []
    for upper, p in zip((True, False), strips):
        lo, hi = p[:, 0].min(), p[:, 0].max()
        d = np.linalg.norm(p - np.array(c), axis=1)
        root, tip, xs = [], [], np.linspace(lo + .0008, hi - .0008, 11)
        for x in xs:
            w = np.abs(p[:, 0] - x) < (hi - lo) / 9
            q, e = p[w], d[w]
            root.append(q[np.argsort(e)[:3]].mean(0)), tip.append(q[np.argsort(-e)[:2]].mean(0))
        root, tip = np.array(root), np.array(tip)
        for a in (root, tip):
            a[1:-1] = a[1:-1] * .5 + (a[:-2] + a[2:]) * .25
        at = lambda a, x: Vector([float(np.interp(x, xs, a[:, k])) for k in range(3)])
        n = 58 if upper else 34
        for i in range(n):
            x = lo + (hi - lo) * (i + rnd.uniform(.2, .8)) / n
            a, b = at(root, x), at(tip, x)
            b = a + (b - a) * (rnd.uniform(.60, .95) if upper else rnd.uniform(.30, .50)) + Vector((rnd.uniform(-.0008, .0008), 0, 0))
            bend = Vector((0, -.0006, -.0010 if upper else .0006))
            w = .00032 if upper else .00016
            j = len(V)
            m_ = (a + b) / 2 + bend
            V += [a - Vector((w, 0, 0)), a + Vector((w, 0, 0)), m_ - Vector((w * .8, 0, 0)), m_ + Vector((w * .8, 0, 0)), b]
            F += [(j, j + 1, j + 3, j + 2), (j + 2, j + 3, j + 4)]
        j, w = len(V), .00055 if upper else .00022
        for x in xs:
            a = at(root, x)
            V += [a + Vector((0, -.0002, -w)), a + Vector((0, -.0002, w))]
        F += [(j + 2 * i, j + 2 * i + 1, j + 2 * i + 3, j + 2 * i + 2) for i in range(len(xs) - 1)]
    return new_mesh("lashes", V, F, mat)


def eyebrow(tree, c, r, sx, mat, under):
    """A stern, slightly lowered brow, hair by hair."""
    import random
    rnd = random.Random(4)
    prof = [(-1.05, .80, .0026), (-.78, .88, .0040), (-.35, 1.02, .0040), (.15, 1.16, .0036), (.70, 1.22, .0028), (1.20, 1.10, .0017), (1.50, .92, .0006)]
    X = [p[0] for p in prof]
    Q = np.array(smooth_profile([(p[0] + 5, p[1]) for p in prof], 6))
    z = lambda x: float(np.interp(x + 5, Q[:, 0], Q[:, 1]))
    h = lambda x: float(np.interp(x, X, [p[2] for p in prof]))

    def on(x, dz, lift):
        o = Vector((c.x + sx * x * r, c.y - .1, c.z + z(x) * r + dz))
        hit, n, *_ = tree.ray_cast(o, Vector((0, 1, 0)))
        return (hit or o) + (n if n else Vector((0, -1, 0))) * lift
    paths = []
    for _ in range(230):
        x = -1.05 + 2.5 * rnd.random() ** 1.08
        k = rnd.uniform(-1, 1)
        far = rnd.uniform(.28, .55) * (1 if x < 1 else .6)
        lean = (.0030 if x < -.6 else .0012) - .0030 * max(0, k)      # upright by the nose, lying down toward the temple
        pts = [on(x + far * q, k * h(x) * (1 - .35 * q) + lean * q, .0001 + .0009 * math.sin(q * 2.6)) for q in (0, .35, .7, 1)]
        paths.append((pts, [Vector((0, -1, 0))] * 4, rnd.uniform(.00022, .00038), 0))
    V, F, _ = blades(paths)
    # A soft tone on the skin beneath them.
    W, G = [], []
    for i in range(15):
        x = -1.0 + 2.35 * i / 14
        W += [on(x, k * h(x) * .72, .00015 if k else .0004) for k in (-1, 0, 1)]
        if i:
            G += [(i * 3 - 3 + q, i * 3 - 2 + q, i * 3 + 1 + q, i * 3 + q) for q in (0, 1)]
    out = []
    for ob in (new_mesh("brow", V, F, mat), new_mesh("under", W, G, under)):
        bm = edit(ob)
        bm.normal_update()
        bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if f.normal.y > 0])
        bm.to_mesh(ob.data)
        bm.free()
        out.append(ob)
    return out


def second():
    body, rig = make_body({"gender": 1.0, "age": .56, "muscle": .50, "weight": .36, "proportions": .72, "height": .66,
                           "race": {"asian": .1, "caucasian": .85, "african": .05}},
                          [("head-rectangular", .35), ("eyebrows-angle-down", .55), ("eyebrows-trans-down", .4)])
    shorts = wear(body, "x_pants01/clothes/toigo_wool_pants/toigo_wool_pants.mhclo")
    boots = wear(body, "x_shoes01/clothes/toigo_ankle_boots_male/toigo_ankle_boots_male.mhclo")
    hair = wear(body, "x_hair01/hair/culturalibre_hair_05/culturalibre_hair_05.mhclo")
    glasses = wear(body, "x_glasses01/clothes/spamrakuen_sagerfrogs_glasses_02/spamrakuen_sagerfrogs_glasses_02.mhclo")
    top = sweater(body, rig, collar=STAND, hem=.13, fit=(.011, .036))
    TargetService.bake_targets(body)
    for m in list(body.modifiers):
        if m.type == "MASK" and m.name != "Hide helpers":
            body.modifiers.remove(m)
    knee = bone(rig, "calf_l")[0].z
    shape_trousers(shorts, rig, cut=knee - .005, fit=.007, flare=.022)
    drape(shorts, [body], lambda c: 1 if c.z > .98 else 0, slack=.03, gap=.004, frames=26)
    drape(top, [body, shorts], sweater_pin(top, rig), slack=.065)
    drape_fix(body, top, shorts, rig, smooth_legs=3)
    tuck(shorts, top, rig)
    subdivide(boots)
    set_material(top, cloth_mat("second_sweater", "#85888c", .92, fabric=KNIT))
    top.data.materials[0]["decal"] = "art/textures/second_lettering.png|back|0|1.45|0.25"
    set_material(shorts, cloth_mat("second_shorts", "#cfcdc6", .85, fabric=LINEN))
    set_material(boots, cloth_mat("second_boots", "#1b1b1e", .45, .6, fabric=LEATHER))
    turn_in(top), turn_in(shorts)
    sweater_coords(top, rig), leg_coords(shorts, rig), boot_coords(boots, rig)
    skirt(top, rig)
    clothes = join([top, shorts, boots, roll_collar(top, body, rig, bpy.data.materials["second_sweater"])] + boot_parts(boots, rig, cloth_mat("sole", "#0f0f11", .8, .8), cloth_mat("welt", "#55504a", .75, .8),
                                                     cloth_mat("lace", "#3a3a3e", .9, .4), material("eyelet", "#a9adb2", .3, 1.0)), "clothes")
    made_of(clothes)
    weather_bake(clothes, 4096, noise_scale=9, detail=fabric, orm_size=2048)
    set_material(hair, cloth_mat("second_hair", "#cfa870", .5, .45))
    hair.data.materials[0]["strands"] = 1
    tone = tuple(v * 1.0 for v in (.812, .660, .440))
    loose = image_mat("second_strands", hair_picture(tone), rough=.48)
    loose.use_backface_culling = False
    cap, strands = comb(hair, body, rig, loose)
    hair = join([hair, cap], "hair")
    weather_bake(hair, 2048, noise_scale=26, detail=hair_detail, orm_size=1024)
    hair = join([hair] + strands, "hair")
    hair.name = hair.data.name = "hair"

    faces = [tuple(p.vertices) for p in body.data.polygons]
    isb = weights(body, ["body"]) > .5
    tree = BVHTree.FromPolygons([v.co.copy() for v in body.data.vertices], [f for f in faces if all(isb[i] for i in f)])
    brow, lash = material("second_brow", "#6f5136", .7), material("second_lash", "#2a2018", .6)
    white = image_mat("second_eye", eye_picture((.33, .43, .49)), rough=.07)
    face = []
    for side, sx in (("l", 1), ("r", -1)):
        e, c, r = eyeball(body, side, white)
        face += [e, lashes(body, side, c, lash), *eyebrow(tree, c, r, sx, brow, material("second_brow_under", "#a67c58", .7))]
    for m in (brow, lash):       # single hairs, seen from both sides
        m.use_backface_culling = False
    face = join(face, "eyes")

    s_ = "x_skins02/skins/"
    skin_color = asset(s_ + "toigo_light_skin_male_bronze/young_lightskinned_male_diffuse_Bronze.png")

    def soft(a, reach):
        """A quick blur: three box passes."""
        for _ in range(3):
            for ax in (0, 1):
                k = np.cumsum(np.concatenate([np.take(a, range(-reach, 0), ax), a, np.take(a, range(0, reach + 1), ax)], ax), ax, dtype=np.float64)
                n = a.shape[ax]
                a = ((np.take(k, range(2 * reach, 2 * reach + n), ax) - np.take(k, range(0, n), ax)) / (2 * reach)).astype(np.float32)
        return a

    def pale(a):
        n = int(math.sqrt(len(a)))
        c = a[:, :3].reshape(n, n, 3).copy()
        # Even out red and yellow patches, keep the light and dark that shape the face.
        g = c.mean(2, keepdims=True)
        tint = c - g
        c = g + soft(tint, n // 170) * .52 + tint.mean((0, 1)) * .20 + tint * .10
        # The body in this picture is far redder than the face. Both get the tone of the face.
        y, x = np.mgrid[0:n, 0:n] / n
        head_ = (np.clip((x - .632) / .006, 0, 1) * np.clip((y - .13) / .01, 0, 1) * np.clip((.83 - y) / .01, 0, 1))[..., None]
        face_ = c[int(n * .35):int(n * .6), int(n * .72):int(n * .9)].mean((0, 1))
        broad = soft(c, n // 24)
        c = c * (1 + ((face_ / np.maximum(broad, .05)) ** .8 - 1) * (1 - head_))
        c = c * np.array([1.05, 1.045, 1.06]) + .035
        a[:, :3], a[:, 3] = c.reshape(-1, 3), 1
        return a

    def pores(a):
        """The sculpted relief on the body; on the head only pores, taken from the colour. The sculpted face has scars."""
        n = int(math.sqrt(len(a)))
        im = bpy.data.images.load(skin_color)
        im.scale(n, n)
        d = np.empty(n * n * 4, np.float32)
        im.pixels.foreach_get(d)
        g = d.reshape(n, n, 4)[:, :, :3].mean(2)
        g = soft(g, 1) - soft(g, 5)
        gx, gy = np.roll(g, -1, 1) - np.roll(g, 1, 1), np.roll(g, -1, 0) - np.roll(g, 1, 0)
        head_ = np.stack([.5 - gx * 1.6, .5 - gy * 1.6, np.ones_like(g)], 2).clip(.38, 1)
        y, x = np.mgrid[0:n, 0:n] / n
        k = (np.clip((x - .632) / .006, 0, 1) * np.clip((y - .13) / .01, 0, 1) * np.clip((.83 - y) / .01, 0, 1))[..., None]
        b = a[:, :3].reshape(n, n, 3)
        b = np.array([.5, .5, 1]) + (b - np.array([.5, .5, 1])) * .6
        a[:, :3], a[:, 3] = (b * (1 - k) + head_ * k).reshape(-1, 3), 1
        return a
    skin_mat = image_mat("second_skin", tint_image(skin_color, "second_skin_color", pale, 2048),
                         tint_image(asset(s_ + "mindfront_aksel_skin/Aksel_Skin_NRM.png"), "second_skin_normal", pores, 2048), rough=.55)
    zz = np.array([v.co.z for v in body.data.vertices])
    is_body = weights(body, ["body"]) > .5
    hands = weights(body, ["hand_l", "hand_r"] + [f"{f}_0{i}_{s}" for f in ("thumb", "index", "middle", "ring", "pinky") for i in (1, 2, 3) for s in "lr"])
    fore = weights(body, ["lowerarm_l", "lowerarm_r"])
    head = weights(body, ["head", "neck_01"])
    chin = bone(rig, "head")[0].z
    neck_top = throat(rig)
    sink(body, lambda c: 1 if abs(c.x) < .1 and 1.3 < c.z < neck_top else 0, .007)
    keep_faces(body, is_body & ((hands > .02) & (hands + fore > .9) | (head > .3) | (zz < knee + .10) & (zz > .10)))
    set_material(body, skin_mat)
    body.name = body.data.name = "skin"

    gm = glasses.data.materials[0]
    tex = next((n.image for n in gm.node_tree.nodes if n.type == "TEX_IMAGE" and n.image), None)
    px = np.array(tex.pixels[:]).reshape(tex.size[1], tex.size[0], 4)
    uv = glasses.data.uv_layers.active.data
    frame, lens = material("glasses_frame", "#121317", .35), material("glasses_lens", "#9fb4bf", .05, alpha=.07)
    ids = []
    for p in glasses.data.polygons:
        u = sum((uv[i].uv for i in p.loop_indices), Vector((0, 0))) / p.loop_total
        c = px[int((u.y % 1) * tex.size[1]) % tex.size[1], int((u.x % 1) * tex.size[0]) % tex.size[0]]
        ids.append(1 if c[3] < .9 or c[2] > .6 else 0)
    print("GLASSES lens faces", sum(ids), "of", len(ids))
    glasses.data.materials.clear()
    glasses.data.materials.append(frame), glasses.data.materials.append(lens)
    glasses.data.polygons.foreach_set("material_index", ids)
    bm = edit(glasses)           # one pane each, not two: the back ones only added haze
    bm.normal_update()
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index == 1 and f.normal.y > -.2], context="FACES")
    bm.to_mesh(glasses.data)
    bm.free()
    glasses.name = glasses.data.name = "glasses"
    finish("second", rig, [body, face, hair, glasses, clothes])
    z = chin + .06
    shots("second", rig, 1.92, [lambda: shot("second_head", (.38, 1.25, z + .04), (0, .02, z - .01), 75, (900, 900)),
                             lambda: shot("second_sweater", (.25, 2.0, 1.45), (0, 0, 1.38), 75, (900, 900))])
    test_poses("second", rig, 1.92)


globals()[sys.argv[sys.argv.index("--") + 1]]()
