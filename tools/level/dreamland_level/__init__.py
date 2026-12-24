"""Building levels for Dreamland in Blender. `./level edit NAME` starts it, tools/level/README.md explains it."""
from . import check, draw, export, panel, parts, shape

# The glTF exporter looks for a class with this name in every add-on.
glTF2ExportUserExtension = export.LightNotes


def register():
    panel.register()


def unregister():
    panel.unregister()
