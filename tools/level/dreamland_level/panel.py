"""The Dreamland tab beside the 3D view."""
import inspect
import os
import subprocess

import bpy
from bpy.app.handlers import persistent
from bpy.props import BoolProperty, EnumProperty, FloatProperty, FloatVectorProperty, StringProperty
from mathutils import Matrix, Vector

from . import check, draw, parts, shape

LEVELS = os.path.join(parts.ROOT, "levels")
state = {"job": None, "said": "", "bad": False, "again": False, "found": None}


def level_name():
    """The level that is open, or None if this is not one of the game's."""
    path = os.path.realpath(bpy.data.filepath) if bpy.data.filepath else ""
    name = os.path.splitext(os.path.basename(path))[0]
    return name if os.path.dirname(path) == os.path.realpath(LEVELS) and not name.startswith("library_") else None


# --- adding things ------------------------------------------------------------

def empty(context, name, kind, size=1.0, at=None, scale=(1, 1, 1)):
    ob = bpy.data.objects.new(name, None)
    ob.empty_display_type, ob.empty_display_size = kind, size
    context.collection.objects.link(ob)
    ob.location = context.scene.cursor.location if at is None else at
    ob.scale = scale
    for o in context.selected_objects:
        o.select_set(False)
    ob.select_set(True)
    context.view_layer.objects.active = ob
    return ob


# name, what to call it, half size of the box if it is one, height of its middle over the cursor
THINGS = {
    "Solid": ("solid", (.5, .5, .5), "A box you cannot walk through. Scale, turn and move it to fit"),
    "Zone": ("zone", (1, 1, 1), "A box that sends an event when you walk in"),
    "Exit": ("exit", (1, .5, 1.2), "A box that leads to another level"),
    "Reset": ("reset", (2, 2, .5), "A box that puts you back at a spot"),
    "Spot": ("spot", None, "A named place. Everyone starts at the one called start"),
    "Item": ("item", None, "Something to pick up. Put its model inside it (parent it), it turns by itself"),
    "Ring": ("ring", None, "Where a fight can break out. The floor inside it should be flat"),
    "Stage": ("stage", None, "The main floor of a battle stage"),
    "Platform": ("platform", None, "A platform you can jump up through. Its origin is the top"),
}


class DREAMLAND_OT_add(bpy.types.Operator):
    bl_idname = "dreamland.add"
    bl_label = "Add"
    bl_options = {"REGISTER", "UNDO"}
    kind: EnumProperty(items=[(k, k, v[2]) for k, v in THINGS.items()])
    name: StringProperty()

    @classmethod
    def description(cls, context, props):
        return THINGS[props.kind][2]

    def execute(self, context):
        name, half, _ = THINGS[self.kind]
        if context.mode != "OBJECT":
            bpy.ops.object.mode_set(mode="OBJECT")
        at = Vector(context.scene.cursor.location)
        if self.kind == "Spot" and "start" not in bpy.data.objects:
            name = "start"
        if self.kind in ("Stage", "Platform") and self.kind == "Stage":
            at = Vector()
        if half:
            ob = empty(context, self.name or name, "CUBE", 1, at + Vector((0, 0, half[2])), half)
        else:
            ob = empty(context, self.name or name, "PLAIN_AXES", .3, at)
        parts.put(ob, self.kind)
        if self.kind == "Zone":
            parts.put(ob, "Zone", event=ob.name)
        if self.kind == "Item":
            parts.put(ob, "Item", event=ob.name)
        if self.kind == "Ring":
            parts.put(ob, "Foe")
        draw.stale()
        return {"FINISHED"}


class DREAMLAND_OT_make(bpy.types.Operator):
    bl_idname = "dreamland.make"
    bl_label = "Make selected"
    bl_options = {"REGISTER", "UNDO"}
    kind: EnumProperty(items=[
        ("Solid", "Solid", "What is selected blocks the way, in its own shape. It must be convex: no dents or holes"),
        ("BOX", "Box solid", "Put a box solid around each selected object, and tie it to the object"),
        ("Ground", "Ground", "Walk on the selected meshes, whatever their shape"),
        ("Door", "Door", "The selected object turns about its own origin to open. Solids tied to it move away with it"),
        ("Item", "Item", "The selected object can be picked up"),
        ("HIDE", "Hide", "Only for collision: shown as wire here, and not at all in the game")])

    @classmethod
    def poll(cls, context):
        return bool(context.selected_objects)

    @classmethod
    def description(cls, context, props):
        return next(i[2] for i in cls.__annotations__["kind"].keywords["items"] if i[0] == props.kind)

    def execute(self, context):
        for ob in list(context.selected_objects):
            if self.kind == "HIDE":
                ob.display_type = "TEXTURED" if ob.display_type == "WIRE" else "WIRE"
            elif self.kind == "BOX":
                corners = [Vector(c) for c in ob.bound_box]
                lo, hi = (Vector(f(c[i] for c in corners) for i in range(3)) for f in (min, max))
                n = empty(context, ob.name + "_solid", "CUBE", 1, (lo + hi) / 2, [max(x, 1e-3) for x in (hi - lo) / 2])
                n.parent = ob
                parts.put(n, "Solid")
            elif self.kind in ("Ground", "Solid") and ob.type != "MESH" and not (ob.type == "EMPTY" and self.kind == "Solid"):
                self.report({"WARNING"}, f"{ob.name} is not a mesh")
            else:
                if self.kind == "Solid" and ob.type == "MESH" and shape.bulge(ob) > check.LOOSE:
                    self.report({"WARNING"}, f"{ob.name} is not convex. Use Box solid, or Ground if you walk on it")
                    continue
                parts.put(ob, self.kind, **({"event": ob.name} if self.kind == "Item" else {}))
        draw.stale()
        return {"FINISHED"}


class DREAMLAND_OT_light(bpy.types.Operator):
    """Add a light"""
    bl_idname = "dreamland.light"
    bl_label = "Add light"
    bl_options = {"REGISTER", "UNDO"}
    sun: BoolProperty()

    def execute(self, context):
        kind = "SUN" if self.sun else "POINT"
        data = bpy.data.lights.new("sun" if self.sun else "lamp", kind)
        ob = bpy.data.objects.new(data.name, data)
        context.collection.objects.link(ob)
        at = Vector(context.scene.cursor.location)
        if self.sun:
            data.energy, data.color, data.use_shadow = 27.8, (1.0, .76, .45), True
            ob.location = at + Vector((9, -11, 14))
            ob.rotation_euler = (at - ob.location).to_track_quat("-Z", "Y").to_euler()
        else:
            data.energy, data.color, data.use_shadow = 90, (1.0, .52, .15), False
            data.use_custom_distance, data.cutoff_distance = True, 9
            ob.location = at + Vector((0, 0, 2.4))
        for o in context.selected_objects:
            o.select_set(False)
        ob.select_set(True)
        context.view_layer.objects.active = ob
        return {"FINISHED"}


class DREAMLAND_OT_part(bpy.types.Operator):
    """Add a part to the selected object"""
    bl_idname = "dreamland.part"
    bl_label = "Add part"
    bl_options = {"REGISTER", "UNDO"}
    kind: StringProperty()
    remove: BoolProperty()

    def execute(self, context):
        owner = context.scene if self.kind == "Air" else context.object
        (parts.drop if self.remove else parts.put)(owner, self.kind)
        draw.stale()
        return {"FINISHED"}


class DREAMLAND_OT_real(bpy.types.Operator):
    """Turn the selected library pieces into objects of this level, so they can be changed here alone"""
    bl_idname = "dreamland.real"
    bl_label = "Unpack piece"
    bl_options = {"REGISTER", "UNDO"}

    @classmethod
    def poll(cls, context):
        return any(o.instance_type == "COLLECTION" for o in context.selected_objects)

    def execute(self, context):
        bpy.ops.object.duplicates_make_real(use_base_parent=True, use_hierarchy=True)
        bpy.ops.object.make_local(type="SELECT_OBJECT")
        draw.stale()
        return {"FINISHED"}


# --- check, export, play --------------------------------------------------------

def run(*args):
    """`./level ...`, on its own, with none of Blender's surroundings."""
    env = {k: v for k, v in os.environ.items() if not k.startswith(("PYTHON", "BLENDER_", "LD_"))}
    log = os.path.join(parts.ROOT, ".cache", "logs", f"editor-{args[0]}.log")
    os.makedirs(os.path.dirname(log), exist_ok=True)
    return subprocess.Popen([os.path.join(parts.ROOT, "level"), *args], cwd=parts.ROOT, env=env, stdin=subprocess.DEVNULL,
                            stdout=open(log, "w"), stderr=subprocess.STDOUT, start_new_session=True)


def redraw():
    for w in bpy.context.window_manager.windows:
        for a in w.screen.areas:
            if a.type == "VIEW_3D":
                a.tag_redraw()


def watch():
    job = state["job"]
    if job is None:
        return None
    if job.poll() is None:
        return .3
    state["job"] = None
    state["bad"] = job.returncode != 0
    state["said"] = "Export failed: try Check" if state["bad"] else "Exported"
    if state["again"]:
        state["again"] = False
        export()
    redraw()
    return .3 if state["job"] else None


def export():
    """In a Blender of its own, from the saved file, so you can go on working."""
    if state["job"] and state["job"].poll() is None:
        state["again"] = True          # saved again meanwhile
        return
    state.update(job=run("build", level_name()), said="Exporting", bad=False)
    if not bpy.app.timers.is_registered(watch):
        bpy.app.timers.register(watch, first_interval=.3)
    redraw()


@persistent
def saved(*_):
    if not bpy.app.background and level_name() and bpy.context.window_manager.dreamland_auto:
        export()


@persistent
def opened(*_):
    parts.load()
    for owner in (*bpy.data.scenes, *bpy.data.objects):
        if not owner.library:
            parts.complete(owner)
    draw.stale()
    state.update(found=None, said="")
    if not bpy.app.background and level_name():
        bpy.app.timers.register(settle, first_interval=.2)


def settle():
    """The first time a level is open in a window: our tab, real materials, and the pieces along the bottom."""
    for w in bpy.context.window_manager.windows:
        s = w.screen
        if s.get("dreamland"):
            continue
        s["dreamland"] = True
        for a in s.areas:
            if a.type == "VIEW_3D":
                a.spaces[0].show_region_ui, a.spaces[0].shading.type = True, "MATERIAL"
                tab = next(r for r in a.regions if r.type == "UI")
                bpy.app.timers.register(lambda tab=tab: setattr(tab, "active_panel_category", "Dreamland"), first_interval=.3)
        view = max((a for a in s.areas if a.type == "VIEW_3D"), key=lambda a: a.width * a.height, default=None)
        if view is None or any(a.ui_type == "ASSETS" for a in s.areas):
            continue
        # Instead of the timeline, which levels have no use for.
        low = next((a for a in s.areas if a.type == "DOPESHEET_EDITOR"), None)
        if low:
            with bpy.context.temp_override(window=w, screen=s, area=low):
                bpy.ops.screen.area_close()
        old = {a.as_pointer() for a in s.areas}
        with bpy.context.temp_override(window=w, screen=s, area=view, region=next(r for r in view.regions if r.type == "WINDOW")):
            bpy.ops.screen.area_split(direction="HORIZONTAL", factor=.27)
        new = next(a for a in s.areas if a.as_pointer() not in old)
        low = min((view, new), key=lambda a: a.y)
        low.ui_type = "ASSETS"
        bpy.app.timers.register(lambda low=low: shelf(low), first_interval=.3)
    return None


def shelf(area):
    p = area.spaces[0].params
    if p is None:
        return .3
    p.asset_library_reference = "Dreamland"
    area.tag_redraw()


class DREAMLAND_OT_check(bpy.types.Operator):
    """Look for mistakes"""
    bl_idname = "dreamland.check"
    bl_label = "Check"

    def execute(self, context):
        state["found"] = [(o.name if o else "", what) for o, what in check.check(context.scene)]
        for name, what in state["found"]:
            self.report({"WARNING"}, f"{name}: {what}" if name else what)
        if not state["found"]:
            self.report({"INFO"}, "No mistakes found")
        return {"FINISHED"}


class DREAMLAND_OT_go(bpy.types.Operator):
    """Select it and look at it"""
    bl_idname = "dreamland.go"
    bl_label = "Go to"
    name: StringProperty()

    def execute(self, context):
        ob = context.scene.objects.get(self.name)
        if ob is None:
            self.report({"INFO"}, f"{self.name} is inside a library piece")
            return {"CANCELLED"}
        for o in context.selected_objects:
            o.select_set(False)
        ob.select_set(True)
        context.view_layer.objects.active = ob
        bpy.ops.view3d.view_selected()
        return {"FINISHED"}


class DREAMLAND_OT_export(bpy.types.Operator):
    """Save, and make the files the game reads"""
    bl_idname = "dreamland.export"
    bl_label = "Export"

    @classmethod
    def poll(cls, context):
        return level_name() is not None

    def execute(self, context):
        auto = context.window_manager.dreamland_auto
        bpy.ops.wm.save_mainfile()
        if not auto or bpy.app.background:
            export()
        return {"FINISHED"}


class DREAMLAND_OT_play(bpy.types.Operator):
    """Save, export and start the game in this level. Leave it open: it follows what you save"""
    bl_idname = "dreamland.play"
    bl_label = "Play"

    @classmethod
    def poll(cls, context):
        return level_name() is not None

    def execute(self, context):
        if bpy.data.is_dirty:
            wm = context.window_manager
            auto, wm.dreamland_auto = wm.dreamland_auto, False         # playing exports by itself
            bpy.ops.wm.save_mainfile()
            wm.dreamland_auto = auto
        run("play", level_name())
        state["said"] = "Starting the game"
        return {"FINISHED"}


# --- the panel -------------------------------------------------------------------

# Views of Skein's values, never a second copy in the .blend.
def colour(field, description):
    def get(scene):
        v = getattr(parts.slot(scene, "Air")[1], field)
        return v.x, v.y, v.z

    def set_rgb(scene, rgb):
        v = getattr(parts.slot(scene, "Air")[1], field)
        v.x, v.y, v.z = rgb

    # The game reads these as sRGB, unlike a Blender lamp's linear colour.
    return FloatVectorProperty(name=field.capitalize(), description=description, subtype="COLOR_GAMMA",
                               size=3, min=0, max=1, get=get, set=set_rgb, options=set())


def ray_fill(scene):
    air = parts.slot(scene, "Air")[1]
    if air.ray_fill == -1:
        return parts.file("registry.json")["dreamland_engine::level::part::Sky"]["x-ray-fill"][air.sky]
    return air.ray_fill


def set_fill(scene, value):
    parts.slot(scene, "Air")[1].ray_fill = value


AIR_LABELS = {"ambient_brightness": "Brightness (cd/m²)", "reflections": "Reflections (cd/m²)",
              "bottom": "Reset below (m)", "fog": "Fog (m, 0 off)"}


def form(layout, owner, short):
    """The fields of a part, drawn from what Skein made of them."""
    c, group = parts.slot(owner, short)
    if group is None or not hasattr(group, "bl_rna"):
        return
    for field, kind in inspect.get_annotations(type(group)).items():
        value = getattr(group, field, None)
        row = layout.row()
        if short == "Air" and field in ("ambient", "backdrop"):
            row.label(text=field.capitalize())
            row.prop(owner, "dreamland_" + field, text="")
        elif short == "Air" and field == "ray_fill":
            row.prop(owner, "dreamland_auto_fill")
            row = layout.row()
            row.enabled = value != -1
            row.prop(owner, "dreamland_ray_fill", slider=True)
        elif short == "Air" and field in AIR_LABELS:
            row.prop(group, field, text=AIR_LABELS[field])
        elif kind.function.__name__ == "PointerProperty":
            inner = inspect.get_annotations(type(value))
            if "skein_enum_index" in inner:
                row.prop(value, "skein_enum_index", text=field.replace("_", " ").capitalize())
            else:
                row.label(text=field.replace("_", " ").capitalize())
                for f in inner:
                    row.prop(value, f, text="")
        else:
            row.prop(group, field, text=field.replace("_", " ").capitalize())


class Tab:
    bl_space_type, bl_region_type, bl_category = "VIEW_3D", "UI", "Dreamland"


class DREAMLAND_PT_level(Tab, bpy.types.Panel):
    bl_label = "Level"

    def draw(self, context):
        l, name = self.layout, level_name()
        l.label(text=name or "Not a level of the game", icon="WORLD" if name else "INFO")
        if not name:
            l.label(text="Levels are saved in levels/")
        row = l.row(align=True)
        row.scale_y = 1.4
        row.operator("dreamland.play", icon="PLAY")
        row.operator("dreamland.export", icon="EXPORT")
        row.operator("dreamland.check", icon="CHECKMARK")
        l.prop(context.window_manager, "dreamland_auto")
        l.prop(context.window_manager, "dreamland_overlay")
        if state["said"]:
            l.label(text=state["said"], icon="ERROR" if state["bad"] else "TIME" if state["job"] else "INFO")
        if state["found"] is not None:
            box = l.box()
            if not state["found"]:
                box.label(text="No mistakes found", icon="CHECKMARK")
            for name, what in state["found"][:12]:
                if name:
                    box.operator("dreamland.go", text=name, icon="RESTRICT_SELECT_OFF").name = name
                col = box.column(align=True)
                line = ""
                for word in what.split():
                    if len(line) + len(word) > 34:
                        col.label(text=line)
                        line = ""
                    line += word + " "
                col.label(text=line)


class DREAMLAND_PT_add(Tab, bpy.types.Panel):
    bl_label = "Add at the 3D cursor"

    def draw(self, context):
        l = self.layout
        g = l.grid_flow(columns=2, even_columns=True, align=True)
        for kind, icon in (("Solid", "CUBE"), ("Spot", "EMPTY_SINGLE_ARROW"), ("Zone", "MOD_WIREFRAME"), ("Exit", "FORWARD"),
                           ("Reset", "LOOP_BACK"), ("Item", "KEYFRAME"), ("Ring", "MESH_CIRCLE")):
            g.operator("dreamland.add", text=kind, icon=icon).kind = kind
        g.operator("dreamland.light", text="Lamp", icon="LIGHT_POINT").sun = False
        g.operator("dreamland.light", text="Sun", icon="LIGHT_SUN").sun = True
        l.label(text="For battle stages")
        row = l.row(align=True)
        for kind in ("Stage", "Platform"):
            row.operator("dreamland.add", text=kind, icon="MESH_CIRCLE").kind = kind
        l.label(text="Make what is selected")
        g = l.grid_flow(columns=2, even_columns=True, align=True)
        for kind, text in (("Solid", "Solid"), ("BOX", "Box solid"), ("Ground", "Ground"), ("Door", "Door"), ("Item", "Item"), ("HIDE", "Hide or show")):
            g.operator("dreamland.make", text=text).kind = kind
        l.operator("dreamland.real", icon="PACKAGE")
        l.label(text="Pieces: Asset Browser, Dreamland", icon="ASSET_MANAGER")


class DREAMLAND_PT_thing(Tab, bpy.types.Panel):
    bl_label = "Selected"

    @classmethod
    def poll(cls, context):
        return context.object is not None and hasattr(context.object, "skein_two")

    def draw(self, context):
        l, ob = self.layout, context.object
        l.prop(ob, "name", text="", icon="OBJECT_DATA")
        if ob.type == "LIGHT" and ob.data.type != "AREA":
            light = ob.data
            l.prop(light, "color")
            l.prop(light, "energy", text="Strength (W/m²)" if light.type == "SUN" else "Power (W)")
            l.prop(light, "use_shadow", text="Shadow")
            if light.type != "SUN":
                l.prop(light, "use_custom_distance")
                if light.use_custom_distance:
                    l.prop(light, "cutoff_distance", text="Reach")
        for short in parts.names(ob):
            box = l.box()
            row = box.row()
            row.label(text=short)
            op = row.operator("dreamland.part", text="", icon="X", emboss=False)
            op.kind, op.remove = short, True
            form(box, ob, short)
        l.menu("DREAMLAND_MT_parts", icon="ADD")


class DREAMLAND_MT_parts(bpy.types.Menu):
    bl_label = "Add part"

    def draw(self, context):
        for short in sorted(set(parts.paths()) - {"Air", "Hidden"} - set(parts.names(context.object))):
            op = self.layout.operator("dreamland.part", text=short)
            op.kind, op.remove = short, False


class DREAMLAND_PT_air(Tab, bpy.types.Panel):
    bl_label = "Light and air"

    def draw(self, context):
        if "Air" in parts.names(context.scene):
            form(self.layout, context.scene, "Air")
        else:
            op = self.layout.operator("dreamland.part", text="Set light and air", icon="ADD")
            op.kind, op.remove = "Air", False


CLASSES = (DREAMLAND_OT_add, DREAMLAND_OT_make, DREAMLAND_OT_light, DREAMLAND_OT_part, DREAMLAND_OT_real, DREAMLAND_OT_check, DREAMLAND_OT_go,
           DREAMLAND_OT_export, DREAMLAND_OT_play, DREAMLAND_PT_level, DREAMLAND_PT_add, DREAMLAND_PT_thing, DREAMLAND_MT_parts, DREAMLAND_PT_air)


@persistent
def changed(*_):
    draw.stale()


def register():
    for c in CLASSES:
        bpy.utils.register_class(c)
    scene = bpy.types.Scene
    scene.dreamland_ambient = colour("ambient", "Light from all sides (sRGB)")
    scene.dreamland_backdrop = colour("backdrop", "Colour of the plain sky and distant fog (sRGB)")
    scene.dreamland_auto_fill = BoolProperty(
        name="Ray fill follows sky", description="Use the sky's fill. Untick to start with that value and adjust it",
        get=lambda s: parts.slot(s, "Air")[1].ray_fill == -1,
        set=lambda s, auto: set_fill(s, -1 if auto else ray_fill(s)), options=set())
    scene.dreamland_ray_fill = FloatProperty(
        name="Ray fill", description="Ambient light kept with ray tracing on: 0 for none, 1 for all",
        min=0, max=1, get=ray_fill, set=set_fill, options=set())
    wm = bpy.types.WindowManager
    wm.dreamland_auto = BoolProperty(name="Export when saving", default=True, description="The running game follows by itself")
    wm.dreamland_overlay = BoolProperty(name="Show parts", default=True, description="Draw solids, zones and the rest over the level")
    # Before Skein's own, which reads what this puts there.
    bpy.app.handlers.load_post.insert(0, opened)
    bpy.app.handlers.save_post.append(saved)
    bpy.app.handlers.depsgraph_update_post.append(changed)
    draw.register()


def unregister():
    draw.unregister()
    bpy.app.handlers.load_post.remove(opened)
    bpy.app.handlers.save_post.remove(saved)
    bpy.app.handlers.depsgraph_update_post.remove(changed)
    del bpy.types.WindowManager.dreamland_auto, bpy.types.WindowManager.dreamland_overlay
    scene = bpy.types.Scene
    del scene.dreamland_ambient, scene.dreamland_backdrop, scene.dreamland_auto_fill, scene.dreamland_ray_fill
    for c in reversed(CLASSES):
        bpy.utils.unregister_class(c)
