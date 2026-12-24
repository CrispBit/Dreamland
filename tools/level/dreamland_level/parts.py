"""The game's level parts on Blender objects. Skein keeps them and draws their forms. This reads and
writes them from Python. What parts there are comes from registry.json, which the game writes."""
import contextlib
import functools
import importlib
import io
import json
import os

import bpy

HERE = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))         # tools/level
ROOT = os.path.dirname(os.path.dirname(HERE))
SKEIN = "bl_ext.user_default.bevy_skein"
TEXTS = {"skein-registry.json": "registry.json", "skein-presets.json": "presets.json"}


def skein(module):
    return importlib.import_module(f"{SKEIN}.{module}")


@functools.lru_cache(None)
def file(name):
    with open(os.path.join(HERE, name)) as f:
        return json.load(f)


def paths():
    """Short name to full name: Solid -> dreamland_engine::level::part::Solid."""
    return {p.rsplit("::", 1)[1]: p for p in file("presets.json")}


def load():
    """Hand Skein the current list of parts. It reads them from texts inside the .blend."""
    file.cache_clear()
    for text, name in TEXTS.items():
        t = bpy.data.texts.get(text) or bpy.data.texts.new(text)
        with open(os.path.join(HERE, name)) as f:
            new = f.read()
        if t.as_string() != new:
            t.from_string(new)
    with contextlib.redirect_stdout(io.StringIO()):
        bpy.ops.wm.reload_skein_registry()


def names(owner):
    """The parts something has, without their values. Cheap."""
    return [c.selected_type_path.rsplit("::", 1)[-1] for c in getattr(owner, "skein_two", ())]


def slot(owner, short):
    """The Skein entry of one part, and the form in it."""
    for c in getattr(owner, "skein_two", ()):
        if c.selected_type_path.rsplit("::", 1)[-1] == short:
            return c, getattr(c, skein("property_groups").hash_over_64(c.selected_type_path), None)
    return None, None


def read(owner):
    """{short name: fields} for everything on it."""
    out = {}
    for c in getattr(owner, "skein_two", ()):
        path = c.selected_type_path
        short = path.rsplit("::", 1)[-1]
        fields = dict(file("presets.json").get(path, {}).get("default") or {})
        got = skein("form_to_object").get_data_from_active_editor(c, skein("property_groups").hash_over_64(path)) if fields else {}
        # What was never set is newer than the file. Skein would call that false, or nothing.
        form = slot(owner, short)[1]
        new = {f for f in fields if form is not None and hasattr(form, f) and not form.is_property_set(f)}
        out[short] = fields | {k: v for k, v in (got or {}).items() if k not in new}
    return out


def complete(owner):
    """Give the parts of something the fields that have been added to the game since, as they are by default."""
    for c in getattr(owner, "skein_two", ()):
        path = c.selected_type_path
        short = path.rsplit("::", 1)[-1]
        form = slot(owner, short)[1]
        default = file("presets.json").get(path, {}).get("default") or {}
        if form is not None and any(hasattr(form, f) and not form.is_property_set(f) for f in default):
            skein("object_to_form").object_to_form(c, skein("property_groups").hash_over_64(path), read(owner)[short])


def drop(owner, short):
    for i, c in reversed(list(enumerate(owner.skein_two))):
        if c.selected_type_path.rsplit("::", 1)[-1] == short:
            owner.skein_two.remove(i)
    owner.active_component_index = 0


def put(owner, short, **fields):
    """Give something a part, or change the one it has."""
    path = paths()[short]
    full = dict(file("presets.json")[path]["default"])
    if short in names(owner):
        full = read(owner)[short]
    wrong = set(fields) - set(full)
    if wrong:
        raise KeyError(f"{short} has no {wrong}")
    drop(owner, short)
    context = bpy.context
    context.window_manager.selected_component = path
    with contextlib.redirect_stdout(io.StringIO()):
        skein("op_insert_component").insert_component_data(context, owner)
        if full:
            c, _ = slot(owner, short)
            skein("object_to_form").object_to_form(c, skein("property_groups").hash_over_64(path), full | fields)
    return owner
