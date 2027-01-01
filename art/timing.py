"""Fight timings in the 3D View sidebar. ./moves edit [Action]"""
import csv
import os
import subprocess
import sys

import bpy

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def timings():
    env = {k: v for k, v in os.environ.items() if not k.startswith(("PYTHON", "BLENDER_", "LD_"))}
    result = subprocess.run([os.path.join(ROOT, "moves"), "frames"], env=env, capture_output=True, text=True)
    if result.returncode:
        raise ValueError(result.stderr.strip() or "Could not read move data")
    actions = {}
    for row in csv.DictReader(result.stdout.splitlines()):
        if row["fighter"] == "Third":
            actions.setdefault(row["move"], []).append(row)
    for name in ("Bolt", "Discharge"):
        actions[name + "Air"] = actions[name]
    return actions


def check_lengths(clips, actions):
    for name, rows in actions.items():
        if name not in clips:
            raise ValueError(f"Missing action {name}")
        last = clips[name][1] - 1
        total = int(rows[0]["total"])
        if last < total:
            raise ValueError(f"{name} ends at frame {last}. Key it through frame {total} to match third.ron.")


class DREAMLAND_OT_frame(bpy.types.Operator):
    bl_idname = "dreamland.frame"
    bl_label = "Go to frame"
    frame: bpy.props.IntProperty()

    def execute(self, context):
        context.scene.frame_set(self.frame)
        return {"FINISHED"}


class DREAMLAND_OT_refresh_moves(bpy.types.Operator):
    bl_idname = "dreamland.refresh_moves"
    bl_label = "Reload frame data"

    def execute(self, context):
        global actions
        try:
            actions = timings()
        except (ValueError, OSError) as error:
            actions = {}
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}
        return {"FINISHED"}


class DREAMLAND_PT_timing(bpy.types.Panel):
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "Dreamland"
    bl_label = "Fight timing"

    def draw(self, context):
        ui = self.layout
        ui.operator("dreamland.refresh_moves", icon="FILE_REFRESH")
        rig = next((o for o in context.scene.objects if o.type == "ARMATURE" and o.animation_data), None)
        if not rig:
            ui.label(text="No animated rig", icon="ERROR")
            return
        ui.template_ID(rig.animation_data, "action")
        a = rig.animation_data.action
        if not a or a.name not in actions:
            ui.label(text="No attack timing for this action")
            return
        rows = actions[a.name]
        move = rows[0]
        now = context.scene.frame_current
        ui.label(text=f"Frame {now}   /   {move['total']}     at 60 Hz")
        if a.frame_range[1] < int(move["total"]):
            ui.label(text=f"Keys end at {a.frame_range[1]:g}", icon="ERROR")

        def jump(row, label, frame):
            row.operator("dreamland.frame", text=f"{label} {frame}", depress=now == int(frame)).frame = int(frame)

        events = ui.row(align=True)
        for field in ("charge", "push", "plant"):
            if move[field]:
                jump(events, field.title(), move[field])
        for hit in rows:
            if not hit["first"]:
                ui.label(text="No contact hitbox")
                break
            active = int(hit["first"]) <= now <= int(hit["last"])
            box = ui.box()
            box.label(text=f"Group {hit['group']}    {hit['damage']}%    {hit['angle']}°", icon="CHECKMARK" if active else "NONE")
            box.label(text=f"{hit['from']} to {hit['to']}    {hit['radius']} m")
            row = box.row(align=True)
            jump(row, "First", hit["first"])
            jump(row, "Last", hit["last"])
        row = ui.row(align=True)
        jump(row, "Interrupt", move["interrupt"])
        if move["interrupt"] != move["on_hit"]:
            jump(row, "On hit", move["on_hit"])
        jump(ui, "End", move["total"])


if __name__ == "__main__":
    actions = timings()
    name = sys.argv[sys.argv.index("--") + 1]
    if name:
        if name not in bpy.data.actions:
            raise ValueError(f"Unknown action: {name}")
        rig = next(o for o in bpy.context.scene.objects if o.type == "ARMATURE")
        bpy.context.view_layer.objects.active = rig
        rig.select_set(True)
        rig.animation_data_create()
        rig.animation_data.action = a = bpy.data.actions[name]
        rig.animation_data.action_slot = a.slots[0]
        scene = bpy.context.scene
        scene.frame_start, scene.frame_end = 0, round(a.frame_range[1])
        scene.frame_set(int(actions.get(name, [{}])[0].get("first") or 0))
    for cls in (DREAMLAND_OT_frame, DREAMLAND_OT_refresh_moves, DREAMLAND_PT_timing):
        bpy.utils.register_class(cls)
    if not bpy.app.background:
        for area in bpy.context.screen.areas:
            if area.type != "VIEW_3D":
                continue
            view = area.spaces.active
            view.show_region_ui = True
            if name and view.region_3d.view_perspective != "CAMERA":
                view.region_3d.view_location = (0, 0, 1)
                view.region_3d.view_distance = 4
            tab = next(r for r in area.regions if r.type == "UI")
            bpy.app.timers.register(lambda tab=tab: setattr(tab, "active_panel_category", "Dreamland"), first_interval=.3)
