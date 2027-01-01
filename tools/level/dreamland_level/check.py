"""The mistakes that can be seen from inside Blender. `./level check` looks at the exported file for the rest."""
import logging
from collections import Counter
from math import isfinite, pi

from io_scene_gltf2.blender.exp.lights import gather_lights_punctual

from . import parts, shape

LOOSE = .02          # metres a solid may be off convex


def check(scene):
    """[(object or None, what is wrong)]"""
    return lighting(scene, require_light=True) + notes(scene)


def lighting(scene, require_light=False):
    """Only invalid values block export. Check also wants at least one light on."""
    out = []
    if air := parts.read(scene).get("Air"):
        for key in ("ambient", "backdrop"):
            if not all(0 <= channel <= 1 for channel in air[key]):
                out.append((None, f"{key.capitalize()} RGB must be between 0 and 1"))
        for key in ("ambient_brightness", "reflections", "fog"):
            if not isfinite(air[key]) or air[key] < 0:
                out.append((None, f"{key.replace('_', ' ').capitalize()} must be finite and at least 0"))
        if not isfinite(air["bottom"]):
            out.append((None, "Reset height must be finite"))
        if air["ray_fill"] != -1 and not 0 <= air["ray_fill"] <= 1:
            out.append((None, "Ray fill must be automatic (-1) or between 0 and 1"))

    # Use the same conversion as export: exposure, temperature and nodes can all change the values.
    settings = {"gltf_lighting_mode": "SPEC", "gltf_extras": False, "log": logging.getLogger(__name__)}
    lit = False
    for ob in lights(scene):
        light = gather_lights_punctual(ob.data, ob.matrix_world.copy().freeze(), settings)
        sun = light["type"] == "directional"
        power = light["intensity"] if sun else light["intensity"] * 4 * pi
        if not 0 <= power <= ob.data.bl_rna.properties["energy"].hard_max:
            out.append((ob, "Light power must be finite and at least 0"))
        elif power > 0:
            lit = True
        if not all(0 <= channel <= 1 for channel in light["color"]):
            out.append((ob, "Light RGB must be between 0 and 1 after tint and temperature"))
        reach = light["range"]
        if not sun and reach is not None and (not isfinite(reach) or round(reach, 4) <= 0):
            out.append((ob, "Custom Distance must be positive in metres after rounding to four decimals"))
    if require_light and not lit:
        out.append((None, "there is no light in it"))
    return out


def lights(scene):
    """Export unpacks pieces first. Check also sees their lights while they are still linked."""
    collections = [scene.collection]
    seen = set()
    for collection in collections:
        if collection in seen:
            continue
        seen.add(collection)
        for ob in collection.all_objects:
            if ob.instance_type == "COLLECTION" and ob.instance_collection:
                collections.append(ob.instance_collection)
            if ob.type == "LIGHT" and ob.data.type != "AREA" and not ob.hide_render and not all(c.hide_render for c in ob.users_collection):
                yield ob


def notes(scene):
    out = []
    all_ = shape.things(scene)
    if any("Stage" in t.parts for t in all_):
        for t in all_:
            if "Stage" in t.parts and t.matrix.translation.length > .01:
                out.append((t.ob, "a battle stage's floor must have its middle at the origin of the level"))
    elif not any("Spot" in t.parts and t.ob.name == "start" for t in all_):
        out.append((None, "there is no spot called start, so nobody knows where to begin"))
    spots = [t for t in all_ if "Spot" in t.parts]
    for name, n in Counter(t.ob.name for t in spots).items():
        if n > 1:
            out.append((next(t.ob for t in spots if t.ob.name == name), f"there are {n} spots called {name}: one is inside a copied piece"))
    known = {t.ob.name for t in spots}
    seen = set()
    for t in all_:
        ob = t.ob
        has = parts.read(ob)
        if t.matrix.determinant() < 0 and any(p in shape.VOLUMES or p in ("Ground", "Door") for p in t.parts):
            out.append((t.inside or ob, "it is mirrored (negative scale): apply the scale"))
        if any(p in shape.VOLUMES for p in t.parts):
            if ob.type == "EMPTY" and ob.empty_display_type != "CUBE":
                out.append((ob, "a volume must be a cube empty or a mesh"))
            elif ob.type not in ("EMPTY", "MESH"):
                out.append((ob, f"a volume must be a cube empty or a mesh, not a {ob.type.lower()}"))
            if min(abs(s) for s in t.matrix.to_scale()) < 1e-4:
                out.append((ob, "it is flat, so nothing can be inside it"))
        if "Solid" in has and ob.type == "MESH" and ob.data not in seen:
            seen.add(ob.data)
            far = shape.bulge(ob)
            if far > LOOSE:
                out.append((ob, f"it is a solid but not convex, by {far:.2f} m: use boxes, or cut it up"))
        if "Ground" in has and ob.type != "MESH":
            out.append((ob, "only a mesh can be ground"))
        if "Reset" in has and has["Reset"]["spot"] not in known:
            out.append((ob, f"it puts you at the spot {has['Reset']['spot']!r}, which is not here"))
        if "Exit" in has and not has["Exit"]["level"]:
            out.append((ob, "it does not say which level it leads to"))
        for p in ("Zone", "Item"):
            if p in has and not has[p]["event"]:
                out.append((ob, f"this {p.lower()} has no event, so nothing will notice"))
        if "Foe" in has and "Ring" not in has:
            out.append((ob, "a foe needs a ring on the same object"))
    if "Air" not in parts.names(scene):
        out.append((None, "the level has no light and air yet: Dreamland tab, Light and air"))
    return out
