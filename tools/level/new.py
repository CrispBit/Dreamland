"""An empty level to start from: `./level new NAME [--stage]`. After `--`: the file, and 1 for a battle stage."""
import sys

import bpy
from mathutils import Vector

import bl_ext.user_default.dreamland_level as level

path, stage = (sys.argv[sys.argv.index("--") + 1:] + [""])[:2]
bpy.ops.wm.read_factory_settings(use_empty=True)          # keeps the add-ons this session has
if not hasattr(bpy.types.WindowManager, "dreamland_auto"):
    import runpy, os
    runpy.run_path(os.path.join(os.path.dirname(os.path.realpath(__file__)), "start.py"))
level.parts.load()
scene = bpy.context.scene
put = level.parts.put

mat = bpy.data.materials.new("plain")
mat.use_nodes = True
mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (.32, .33, .34, 1)
mat.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .9
if stage:
    bpy.ops.mesh.primitive_cylinder_add(vertices=64, radius=11, depth=1.2, location=(0, 0, -.6))
    floor = bpy.context.object
    floor.name = floor.data.name = "floor"
    floor.data.materials.append(mat)
    bpy.ops.dreamland.add(kind="Stage")
    scene.cursor.location = (0, 0, 3.1)
    bpy.ops.dreamland.add(kind="Platform")
    bpy.ops.mesh.primitive_cylinder_add(vertices=48, radius=2.3, depth=.3, location=(0, 0, 2.95))
    top = bpy.context.object
    top.name = top.data.name = "platform_top"
    top.data.materials.append(mat)
    put(scene, "Air", sky="Storm", fog=0.0, music="fight")
else:
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=20, y_subdivisions=20, size=20)
    ground = bpy.context.object
    ground.name = ground.data.name = "floor"
    ground.data.materials.append(mat)
    put(ground, "Ground")
    scene.cursor.location = (0, -6, 0)
    bpy.ops.dreamland.add(kind="Spot")
    put(scene, "Air")
scene.cursor.location = Vector()
bpy.ops.dreamland.light(sun=True)
bpy.ops.wm.save_as_mainfile(filepath=path)
