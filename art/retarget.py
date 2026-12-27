"""Puts an animation made for the Quaternius mannequin (CC0) on one of our own skeletons.

A sample is what a body does at one moment, without its proportions: how far every bone has turned from its
rest, where the hips are, and where the ankles are. Everything is in Blender's axes, facing +Y, in metres.
"""
import math

import bpy
from mathutils import Matrix, Quaternion, Vector

TRUNK = ["pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "head"]
LIMBS = [f"{b}_{s}" for s in "lr" for b in ("clavicle", "upperarm", "lowerarm", "hand", "thigh", "calf", "foot")]
BONES = TRUNK + LIMBS
RIGIFY = {
    "pelvis": "DEF-hips", "spine_01": "DEF-spine.001", "spine_02": "DEF-spine.002", "spine_03": "DEF-spine.003",
    "neck_01": "DEF-neck", "head": "DEF-head", "clavicle": "DEF-shoulder", "upperarm": "DEF-upper_arm",
    "lowerarm": "DEF-forearm", "hand": "DEF-hand", "thigh": "DEF-thigh", "calf": "DEF-shin", "foot": "DEF-foot",
    "middle_01": "DEF-f_middle.01", "index_01": "DEF-f_index.01", "pinky_01": "DEF-f_pinky.01",
}
ABOUT = Matrix.Rotation(math.pi, 3, "Z")  # the mannequin looks along -Y
X = Vector((1, 0, 0))


def find(rig, name):
    """The mannequin's name for one of our bones."""
    bones = rig.data.bones
    base, side = (name[:-2], name[-2:]) if name[-2:] in ("_l", "_r") else (name, "")
    for n in (name, name.capitalize(), RIGIFY.get(base, "") + side.replace("_", ".").upper()):
        if n in bones:
            return n
    raise KeyError(name)


def basis(d, h):
    """A turn made from which way a bone lies and what it folds round."""
    d = d.normalized()
    h = (h - d * d.dot(h)).normalized()
    return Matrix((d, h, d.cross(h))).transposed()


class Rig:
    """Where the joints of a skeleton are at rest, and which way its limbs fold."""

    def __init__(self, rig, about=Matrix.Identity(3)):
        self.rig, self.about = rig, about
        self.name = {b: find(rig, b) for b in BONES}
        at = lambda b: about @ rig.data.bones[find(rig, b)].head_local
        self.at = {b: at(b) for b in BONES}
        self.frame = {}
        for s in "lr":
            a, b, c = self.at["upperarm_" + s], self.at["lowerarm_" + s], self.at["hand_" + s]
            fold = (c - b).cross(b - a)
            if fold.length < 0.02 * (c - b).length * (b - a).length * 5:
                fold = Vector((0, 0, 1 if s == "l" else -1))  # arms straight out, palms down
            self.frame["upperarm_" + s] = basis(b - a, fold)
            self.frame["lowerarm_" + s] = basis(c - b, fold)
            self.frame["hand_" + s] = basis(at("middle_01_" + s) - c, at("pinky_01_" + s) - at("index_01_" + s))
            h, k, f = self.at["thigh_" + s], self.at["calf_" + s], self.at["foot_" + s]
            self.frame["thigh_" + s] = basis(k - h, X)
            self.frame["calf_" + s] = basis(f - k, X)
        self.hip = (self.at["thigh_l"].z + self.at["thigh_r"].z) / 2


ABOVE = {"spine_01": "pelvis", "spine_02": "spine_01", "spine_03": "spine_02", "neck_01": "spine_03"} | {
    f"{b}_{s}": p if p == "spine_03" else f"{p}_{s}" for s in "lr" for b, p in
    (("clavicle", "spine_03"), ("upperarm", "clavicle"), ("lowerarm", "upperarm"), ("hand", "lowerarm"))}


class Sample:
    """`loose` is for feet off the ground: how much one belongs to its shin instead of the floor, and how it is bent there."""

    def __init__(self, turn, hips, ankle, loose=None):
        self.turn, self.hips, self.ankle = turn, hips, ankle
        self.loose = loose or {s: (0.0, Quaternion()) for s in "lr"}

    def copy(self):
        return Sample({k: v.copy() for k, v in self.turn.items()}, self.hips.copy(), {k: v.copy() for k, v in self.ankle.items()}, dict(self.loose))

    def mix(self, o, k):
        # Each bone as the one it hangs on sees it: a bent elbow stays bent the right way.
        turn = {}
        for b in BONES:
            up = ABOVE.get(b)
            if up:
                was, to = self.turn[up].inverted() @ self.turn[b], o.turn[up].inverted() @ o.turn[b]
                turn[b] = turn[up] @ was.slerp(to, k)
            else:
                turn[b] = self.turn[b].slerp(o.turn[b], k)
        loose = {}
        for s in "lr":
            (a, x), (b, y) = self.loose[s], o.loose[s]
            # On the floor it has no bend of its own, so there it takes the other's.
            loose[s] = (a + (b - a) * k, (x if b == 0 else y if a == 0 else x.slerp(y, k)))
        return Sample(turn, self.hips.lerp(o.hips, k), {s: self.ankle[s].lerp(o.ankle[s], k) for s in "lr"}, loose)


def take(src, dst, clip, seconds):
    """What the mannequin does in a clip at some moments, for the skeleton `dst`."""
    rig, scene = src.rig, bpy.context.scene
    rig.animation_data_create()
    action = bpy.data.actions[clip]
    rig.animation_data.action = action
    if action.slots:
        rig.animation_data.action_slot = action.slots[0]
    scale = dst.hip / src.hip
    out = []
    for t in seconds:
        f = t * scene.render.fps
        scene.frame_set(math.floor(f), subframe=f - math.floor(f))
        turn = {}
        for b in BONES:
            pb = rig.pose.bones[src.name[b]]
            was, now = pb.bone.matrix_local.to_3x3(), pb.matrix.to_3x3().normalized()
            m = src.about @ now @ was.inverted() @ src.about.transposed()
            if b in src.frame:
                m = m @ src.frame[b] @ dst.frame[b].transposed()
            turn[b] = m.to_quaternion()
        at = lambda b: src.about @ rig.pose.bones[src.name[b]].head
        hips = (at("pelvis") - src.at["pelvis"]) * scale
        ankle = {}
        for s in "lr":
            a = at("foot_" + s)
            ankle[s] = Vector((a.x * scale, a.y * scale, dst.at["foot_" + s].z + (a.z - src.at["foot_" + s].z) * scale))
        out.append(Sample(turn, hips, ankle))
    return out


def joints(dst, s):
    """Where every joint is, and the turns, once the legs have been bent so that the ankles are where they should be."""
    at, turn = {}, {k: v.copy() for k, v in s.turn.items()}
    up = {"spine_01": "pelvis", "spine_02": "spine_01", "spine_03": "spine_02", "neck_01": "spine_03", "head": "neck_01"}
    for c in "lr":
        up |= {f"clavicle_{c}": "spine_03", f"upperarm_{c}": f"clavicle_{c}", f"lowerarm_{c}": f"upperarm_{c}",
               f"hand_{c}": f"lowerarm_{c}", f"thigh_{c}": "pelvis"}
    at["pelvis"] = dst.at["pelvis"] + s.hips
    for b in BONES[1:]:
        if b in up:
            at[b] = at[up[b]] + turn[up[b]] @ (dst.at[b] - dst.at[up[b]])
    for c in "lr":
        thigh, calf, foot = "thigh_" + c, "calf_" + c, "foot_" + c
        upper, lower = (dst.at[calf] - dst.at[thigh]).length, (dst.at[foot] - dst.at[calf]).length
        d = s.ankle[c] - at[thigh]
        long = min(max(d.length, abs(upper - lower) + 0.02), (upper + lower) * 0.998)
        d.normalize()
        # The knee stays in the plane it was animated in.
        hinge = turn[thigh] @ (dst.frame[thigh] @ Vector((0, 1, 0)))
        hinge = (hinge - d * d.dot(hinge)).normalized()
        out = hinge.cross(d)
        if out.dot(turn[thigh] @ Vector((0, 1, 0))) < 0 and abs(d.z) > 0.5:
            out = -out
        along = (upper * upper - lower * lower + long * long) / (2 * long)
        knee = at[thigh] + d * along + out * math.sqrt(max(upper * upper - along * along, 0))
        ankle = at[thigh] + d * long
        turn[thigh] = (basis(knee - at[thigh], hinge) @ dst.frame[thigh].transposed()).to_quaternion()
        turn[calf] = (basis(ankle - knee, hinge) @ dst.frame[calf].transposed()).to_quaternion()
        at[calf], at[foot] = knee, ankle
        free, bend = s.loose[c]
        if free > 0:
            turn[foot] = turn[foot].slerp(turn[calf] @ bend, free)
    return at, turn


def pose(dst, s, frame=None):
    """Bend the armature like that, and key it."""
    at, turn = joints(dst, s)
    for b in BONES:
        pb = dst.rig.pose.bones[dst.name[b]]
        rest = pb.bone.matrix_local
        up = pb.parent
        while up and up.name not in at:
            up = up.parent
        # What the bone does relative to the one it hangs on, in its own axes.
        above = turn[up.name].to_matrix() if up else Matrix.Identity(3)
        own = rest.to_3x3()
        local = own.inverted() @ above.inverted() @ turn[b].to_matrix() @ own
        pb.rotation_mode = "QUATERNION"
        q = local.to_quaternion()
        if frame is not None and pb.rotation_quaternion.dot(q) < 0:
            q.negate()
        pb.rotation_quaternion = q
        if b == "pelvis":
            pb.location = own.inverted() @ s.hips
        if frame is not None:
            pb.keyframe_insert("rotation_quaternion", frame=frame)
            if b == "pelvis":
                pb.keyframe_insert("location", frame=frame)
