"""What a level looks like to the game: every object with a part, those inside collection instances too,
and the volumes they stand for."""
from dataclasses import dataclass

import bmesh
import bpy
from mathutils import Matrix, Vector

from . import parts

# These take up room. A cube empty is a box, a mesh its own shape.
VOLUMES = ("Solid", "Zone", "Exit", "Reset")
CORNERS = [Vector((x, y, z)) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)]


@dataclass
class Thing:
    ob: bpy.types.Object
    matrix: Matrix
    parts: list            # short names
    inside: bpy.types.Object | None = None       # the instance it came from

    @property
    def box(self):
        """Corners of a cube empty, in the world."""
        return [self.matrix @ (c * self.ob.empty_display_size) for c in CORNERS]


def world(ob):
    """Where something is, worked out here: Blender does not keep it up to date for objects that are
    only in the library."""
    return world(ob.parent) @ ob.matrix_parent_inverse @ ob.matrix_basis if ob.parent else ob.matrix_basis.copy()


def things(scene, deep=True):
    """Everything with a part on it."""
    out = []

    def walk(objects, matrix, inside, depth):
        for ob in objects:
            has = parts.names(ob)
            m = matrix @ world(ob) if matrix else ob.matrix_world.copy()
            if has:
                out.append(Thing(ob, m, has, inside))
            if deep and depth < 8 and ob.instance_type == "COLLECTION" and ob.instance_collection:
                c = ob.instance_collection
                walk(c.all_objects, m @ Matrix.Translation(-c.instance_offset), inside or ob, depth + 1)
    walk(scene.objects, None, None, 0)
    return out


def bulge(ob):
    """How far, in metres, a mesh is from convex: how much sticks out past any of its own faces."""
    scale = ob.matrix_world.to_scale()
    bm = bmesh.new()
    bm.from_mesh(ob.data)
    bm.transform(Matrix.Diagonal((*scale, 1)))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    worst = 0.0
    points = [v.co.copy() for v in bm.verts]
    if len(points) * len(bm.faces) > 2_000_000:
        bm.free()
        return 99.0             # nothing this fine is meant as a plain solid
    for f in bm.faces:
        if f.calc_area() < 1e-8:
            continue
        n, d = f.normal, f.normal.dot(f.verts[0].co)
        worst = max(worst, max(n.dot(p) for p in points) - d)
    bm.free()
    return worst
