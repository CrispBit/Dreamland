"""Turns a plain Blender into the level editor. `./level` starts it like this."""
import os
import sys

import addon_utils
import bpy

HERE = os.path.dirname(os.path.realpath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
for name in ("bevy_skein", "dreamland_level"):
    if addon_utils.enable(f"bl_ext.user_default.{name}", default_set=True) is None:
        sys.exit(f"could not start the {name} add-on")

prefs = bpy.context.preferences
prefs.view.show_splash = False
if "Dreamland" not in prefs.filepaths.asset_libraries:
    bpy.ops.preferences.asset_library_add(directory=os.path.join(ROOT, "levels"))
    lib = prefs.filepaths.asset_libraries[-1]
    lib.name = "Dreamland"
    # Pieces stay linked to the library: change one there and every level has the new one.
    lib.import_method = "LINK"

import bl_ext.user_default.dreamland_level as level  # noqa: E402

level.parts.load()
