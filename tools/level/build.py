"""Export the open level: `./level build NAME`."""
import os
import sys
import time

import bpy

import bl_ext.user_default.dreamland_level as level

began = time.time()
name = os.path.splitext(os.path.basename(bpy.data.filepath))[0]
scene = bpy.context.scene
out = os.environ.get("LEVEL_OUT") or os.path.join(level.parts.ROOT, "assets", "levels")
for ob, what in level.check.check(scene):
    print(f"LEVEL {name}: {ob.name + ': ' if ob else ''}{what}")
level.export.prepare(scene)
for retro in (False, True):
    if retro:
        level.export.retro(scene)
    n, nodes, mb = level.export.write(os.path.join(out, *(["retro"] if retro else []), name + ".glb"), "AUTO" if retro else "JPEG")
    print(f"LEVEL {name}{' retro' if retro else ''}: {n} things in {nodes} nodes, {mb:.2f} MB, {time.time() - began:.0f} s")
sys.stdout.flush()
