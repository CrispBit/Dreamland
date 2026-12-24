"""Draws what the game sees over the level: volumes, spots and rings in their own colours, with names."""
import math

import blf
import bpy
import gpu
from bpy_extras.view3d_utils import location_3d_to_region_2d
from gpu_extras.batch import batch_for_shader
from mathutils import Vector

from . import parts, shape

COLOURS = {
    "Solid": (.95, .75, .20), "Zone": (.30, .85, 1.0), "Exit": (.35, 1.0, .45), "Reset": (1.0, .30, .25),
    "Spot": (1.0, 1.0, 1.0), "Item": (1.0, .55, .95), "Door": (.75, .55, 1.0), "Ring": (1.0, .55, .15),
    "Stage": (1.0, .55, .15), "Platform": (1.0, .75, .35), "Ground": (.45, .9, .55),
}
EDGES = [(a, b) for a in range(8) for b in range(a + 1, 8) if bin(a ^ b).count("1") == 1]
FACES = [(0, 1, 3), (0, 3, 2), (4, 6, 7), (4, 7, 5), (0, 4, 5), (0, 5, 1), (2, 3, 7), (2, 7, 6), (0, 2, 6), (0, 6, 4), (1, 5, 7), (1, 7, 3)]

handles = []
cache = {"stale": True, "scene": None, "lines": None, "fills": None, "labels": []}


def stale(*_):
    cache["stale"] = True


def label(t):
    ob, has = t.ob, parts.read(t.ob)
    more = []
    for p, field in (("Zone", "event"), ("Item", "event"), ("Exit", "level"), ("Reset", "spot"), ("Door", "opens_on")):
        if has.get(p, {}).get(field):
            more.append(has[p][field])
    if "Foe" in has:
        more.append(has["Foe"]["who"])
    return ob.name + (f" ({', '.join(more)})" if more else "")


def build(scene):
    lines, line_colours, fills, fill_colours, labels = [], [], [], [], []

    def ring(m, r, c, n=64):
        ps = [m @ Vector((r * math.cos(i / n * math.tau), r * math.sin(i / n * math.tau), 0)) for i in range(n)]
        for i in range(n):
            lines.extend((ps[i], ps[(i + 1) % n]))
            line_colours.extend(((*c, 1),) * 2)

    for t in shape.things(scene):
        kind = next((k for k in COLOURS if k in t.parts), None)
        if kind is None or t.ob.hide_get() if t.inside is None else kind is None:
            continue
        c, at = COLOURS[kind], t.matrix.translation
        if t.ob.type == "EMPTY" and any(p in shape.VOLUMES for p in t.parts):
            box = t.box
            for a, b in EDGES:
                lines.extend((box[a], box[b]))
                line_colours.extend(((*c, .9),) * 2)
            for f in FACES:
                fills.extend(box[i] for i in f)
                fill_colours.extend(((*c, .10),) * 3)
        if kind == "Spot":
            m = t.matrix
            tip = m @ Vector((0, .9, .05))
            for a, b in ((m @ Vector((0, 0, .05)), tip), (tip, m @ Vector((-.2, .6, .05))), (tip, m @ Vector((.2, .6, .05))), (at, at + Vector((0, 0, 1.8)))):
                lines.extend((a, b))
                line_colours.extend(((*c, 1),) * 2)
            ring(m, .3, c, 24)
        for p in ("Ring", "Stage", "Platform"):
            if p in t.parts:
                flat = t.matrix.copy()
                flat.normalize()
                ring(flat, parts.read(t.ob)[p]["radius"], c, 96)
        if kind == "Solid" or kind == "Ground":
            continue           # there are too many of these to name them all
        labels.append((at + Vector((0, 0, 1.9 if kind == "Spot" else .3)), label(t), c))
    line, fill = gpu.shader.from_builtin("POLYLINE_SMOOTH_COLOR"), gpu.shader.from_builtin("SMOOTH_COLOR")
    cache.update(
        stale=False, scene=scene, labels=labels,
        lines=batch_for_shader(line, "LINES", {"pos": lines, "color": line_colours}) if lines else None,
        fills=batch_for_shader(fill, "TRIS", {"pos": fills, "color": fill_colours}) if fills else None)


def on(context):
    wm = context.window_manager
    return getattr(wm, "dreamland_overlay", True) and context.space_data.overlay.show_overlays


def world():
    context = bpy.context
    if not on(context):
        return
    if cache["stale"] or cache["scene"] != context.scene:
        build(context.scene)
    gpu.state.blend_set("ALPHA")
    gpu.state.depth_test_set("LESS_EQUAL")
    if cache["fills"]:
        s = gpu.shader.from_builtin("SMOOTH_COLOR")
        gpu.state.depth_mask_set(False)
        cache["fills"].draw(s)
    if cache["lines"]:
        s = gpu.shader.from_builtin("POLYLINE_SMOOTH_COLOR")
        s.uniform_float("viewportSize", gpu.state.viewport_get()[2:])
        s.uniform_float("lineWidth", 1.6)
        cache["lines"].draw(s)
    gpu.state.depth_test_set("NONE")
    gpu.state.blend_set("NONE")


def text():
    context = bpy.context
    if not on(context):
        return
    eye = context.region_data.view_matrix.inverted().translation
    size = 12 * context.preferences.system.ui_scale
    for at, s, c in cache["labels"]:
        if context.region_data.is_perspective and (at - eye).length > 80:
            continue
        p = location_3d_to_region_2d(context.region, context.region_data, at)
        if p is None:
            continue
        blf.size(0, size)
        blf.enable(0, blf.SHADOW)
        blf.shadow(0, 3, 0, 0, 0, .9)
        blf.color(0, *c, 1)
        blf.position(0, p.x - blf.dimensions(0, s)[0] / 2, p.y, 0)
        blf.draw(0, s)
        blf.disable(0, blf.SHADOW)


def register():
    view = bpy.types.SpaceView3D
    handles.append(view.draw_handler_add(world, (), "WINDOW", "POST_VIEW"))
    handles.append(view.draw_handler_add(text, (), "WINDOW", "POST_PIXEL"))


def unregister():
    for h in handles:
        bpy.types.SpaceView3D.draw_handler_remove(h, "WINDOW")
    handles.clear()
