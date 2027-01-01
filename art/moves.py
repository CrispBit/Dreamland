"""The third's moves, as animations in Blender.

  ./moves edit DashAttack     open the action with its hit windows in the Dreamland sidebar
  ./moves frames              print the fight's timing and damage as CSV, one row per hitbox
  ./moves check               check saved actions against those timings and the baked clips
  ./moves export              check and bake saved actions before building
  ./moves preview DIR third DashAttack    see the first and last live frames with hitboxes

  blender -b --python art/moves.py -- make [Jab1 ...]     build them from the templates and the changes below
  blender -b --python art/moves.py -- export              bake art/moves/third.blend into the fight
  blender -b --python-exit-code 1 --python art/moves.py -- check   compare saved actions with third.clips, without writing
  blender -b --python art/moves.py -- look DIR [Jab1 ...] pictures of every other frame, from the side

art/moves/third.blend is the source: open it, pick an action and change it by hand, then export. `make` writes only
the actions it is told to (all of them if there is no file yet), so whatever was changed by hand in others stays.
Frame n of an action is frame n of the move in the fight, 60 a second. A run is one whole stride, left foot first.
Start at frame 0. For loops key the first pose again at the end; that last frame isn't exported.
"""
import math
import os
import struct
import sys
import tempfile

import bpy
from mathutils import Euler, Matrix, Quaternion, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import retarget as R  # noqa: E402

BLEND = os.path.join(HERE, "moves", "third.blend")
OUT = os.path.join(HERE, "..", "crates", "fight", "data", "third.clips")
PACK = os.environ.get("MOVES", os.path.join(HERE, "..", ".cache", "packs", "moves"))
STRIDE = 32  # samples in a run
IDLE = 72
SOLE, BALL = 0.078, 0.138  # the ankle over the floor, and how far ahead of it the ball of the foot is


# --- changing a sample ------------------------------------------------------------------

def tilt(forward=0.0, right=0.0, lean=0.0):
    """Degrees forward, to his right, and leaning to his right."""
    return (Matrix.Rotation(-math.radians(right), 3, "Z") @ Matrix.Rotation(-math.radians(forward), 3, "X")
            @ Matrix.Rotation(math.radians(lean), 3, "Y")).to_quaternion()


UPPER = ["spine_01", "spine_02", "spine_03", "neck_01", "head"] + [f"{b}_{s}" for s in "lr" for b in ("clavicle", "upperarm", "lowerarm", "hand")]


def twist(s, pelvis=(0, 0, 0), chest=(0, 0, 0), head=(0, 0, 0)):
    """Turns the hips with all above them, then the chest, then the head. Feet stay where they are."""
    q = tilt(*pelvis)
    for b in ["pelvis"] + UPPER:
        s.turn[b] = q @ s.turn[b]
    for i, b in enumerate(("spine_01", "spine_02", "spine_03")):
        q = Quaternion().slerp(tilt(*chest), (0.25, 0.35, 0.4)[i])
        for c in UPPER[i:]:
            s.turn[c] = q @ s.turn[c]
    for i, b in enumerate(("neck_01", "head")):
        q = Quaternion().slerp(tilt(*head), (0.4, 0.6)[i])
        for c in UPPER[3 + i:5]:
            s.turn[c] = q @ s.turn[c]
    return s


Z = Vector((0, 0, 1))


def bent(q):
    """How far a turn bends whoever stands up: forward and to his right, in degrees."""
    u = q @ Z
    return math.degrees(math.atan2(u.y, u.z)), math.degrees(math.atan2(u.x, u.z))


def rebend(q, forward, right):
    """The same turn round the upright, bent that far instead."""
    u, to = q @ Z, Vector((math.tan(math.radians(right)), math.tan(math.radians(forward)), 1)).normalized()
    return u.rotation_difference(to) @ q


# The mannequin slouches: its hips are tucked under and its back is round, most of it in one joint. This is how far its
# hips, its back and its head are bent forward when it runs, and how far his are.
SLOUCH = {"run": ((28, 33, 16), (13, 12, 6))}


def posture(s, way, keep=0.4):
    """Stands him up straight. Of what the mannequin does besides, bending and leaning, he keeps a share."""
    (hips, back, head), (own_hips, own_back, own_head) = SLOUCH[way]
    was = {b: s.turn[b].copy() for b in ["pelvis"] + UPPER}
    f, r = bent(was["pelvis"])
    s.turn["pelvis"] = rebend(was["pelvis"], own_hips + (f - hips) * (keep + 0.3), r * 0.7)
    rel = was["pelvis"].inverted() @ was["spine_03"]
    f, r = bent(rel)
    long = math.hypot(f, r) or 1.0
    k = max(own_back + (long - back) * keep, 0.0) / long
    rel = rebend(rel, f * k, r * k)
    # Spread over the whole of it, so there is no hump.
    for b, k in (("spine_01", 0.30), ("spine_02", 0.65), ("spine_03", 1.0)):
        s.turn[b] = s.turn["pelvis"] @ Quaternion().slerp(rel, k)
    f, r = bent(was["head"])
    s.turn["head"] = rebend(was["head"], own_head + (f - head) * keep, r * keep)
    s.turn["neck_01"] = s.turn["spine_03"].slerp(s.turn["head"], 0.45)
    # The shoulders go with the chest, the arms half of the way: they would cover his face.
    q = s.turn["spine_03"] @ was["spine_03"].inverted()
    for b in UPPER[5:]:
        s.turn[b] = (q if b.startswith("clavicle") else Quaternion().slerp(q, 0.45)) @ was[b]
    return s


def smooth(x):
    x = min(max(x, 0.0), 1.0)
    return x * x * (3 - 2 * x)


# --- the moves --------------------------------------------------------------------------
#
# How every blow is made, after watching how Smash does it frame by frame: a few poses that each read at a glance, and
# hardly anything between them. He gathers himself (one pose, held), the blow is all there on the first frame that hits,
# the limb straight, and he stays in it, almost still. Then he drops out of it quickly and settles slowly, low first,
# into the same guard that everything begins from. His feet are wide apart, and from his head to the foot behind is one
# long line.

def body(T, hips=(0, -0.02, -0.15), pelvis=(4, 22, 0), chest=(13, 34, 0), head=(8, 4, 0), left=None, right=None,
         front=(-0.16, 0.31, -12, 0), back=(0.20, -0.33, 38, 8), kick=None, toes=0, palms=False, off=None, little=(None, None)):
    """One pose. Angles are where that part of him faces: (forward, to his right, leaning to his right), in degrees.
    Hands are (right, ahead, up) from the ground under him, feet (right, ahead, turned out, heel up),
    and those off the ground, in `off`, (right, ahead, up, toes down). `little` is where the little finger of each hand is."""
    left, right = left or (-0.12, 0.45, 1.29), right or (0.16, 0.24, 1.25)
    s = R.Sample({b: Quaternion() for b in R.BONES}, Vector(hips), {})
    s.turn["pelvis"], s.turn["spine_03"], s.turn["head"] = tilt(*pelvis), tilt(*chest), tilt(*head)
    for b, k in (("spine_01", 0.30), ("spine_02", 0.65)):
        s.turn[b] = s.turn["pelvis"].slerp(s.turn["spine_03"], k)
    s.turn["neck_01"] = s.turn["spine_03"].slerp(s.turn["head"], 0.5)
    for c, f in (("l", front), ("r", back)):
        s.turn["thigh_" + c] = s.turn["calf_" + c] = s.turn["pelvis"].slerp(tilt(0, f[2]), 0.5)
        plant(s, c, f[2], f[3], f[:2])
    for c, (*at, down) in ({"r": (*kick, toes)} if kick else off or {}).items():
        s.ankle[c] = Vector(at)
        # Which way the knee goes.
        s.turn["thigh_" + c] = tilt(0, pelvis[1] * 0.4 + 6, 0) if kick else s.turn["pelvis"] @ tilt(0, -7 if c == "l" else 7)
        _, turn = R.joints(T.me, s)
        s.turn["thigh_" + c], s.loose[c] = turn["thigh_" + c], (1.0, tilt(down))
    for c, to in (("l", Vector(left)), ("r", Vector(right))):
        side = -1 if c == "l" else 1
        up, fore, hand = "upperarm_" + c, "lowerarm_" + c, "hand_" + c
        s.turn["clavicle_" + c] = s.turn["spine_03"]
        at, _ = R.joints(T.me, s)
        seen = s.turn["spine_03"].inverted() @ (to - at[up])
        # The shoulder goes along with the hand, ahead and up.
        s.turn["clavicle_" + c] = s.turn["spine_03"] @ tilt(0, -side * max(min(seen.y / 0.55, 1), -0.5) * 15, -side * max(min(seen.z / 0.55, 1), 0) * 20)
        at, _ = R.joints(T.me, s)
        a, b = (T.me.at[fore] - T.me.at[up]).length, (T.me.at[hand] - T.me.at[fore]).length
        d = to - at[up]
        long = min(max(d.length, 0.16), (a + b) * 0.995)
        d.normalize()
        # Elbows hang, a little out from him.
        out = s.turn["spine_03"] @ Vector((side * 0.55, -0.25, -0.9))
        out = (out - d * d.dot(out)).normalized()
        along = (a * a - b * b + long * long) / (2 * long)
        elbow, end = at[up] + d * along + out * math.sqrt(max(a * a - along * along, 0)), at[up] + d * long
        hinge = (end - elbow).cross(elbow - at[up])
        s.turn[up] = (R.basis(elbow - at[up], hinge) @ T.me.frame[up].transposed()).to_quaternion()
        s.turn[fore] = (R.basis(end - elbow, hinge) @ T.me.frame[fore].transposed()).to_quaternion()
        # Fists in line with the arm, upright close to him and palm down when it is out; open palms push.
        points = Vector((0, 0.35, 1)) if palms else end - elbow
        out = 1 if palms else smooth((long / (a + b) - 0.65) / 0.3)
        s.turn[hand] = (R.basis(points, Vector(little[c == "r"] or (side * (0.35 + 0.65 * out), 0, out - 1))) @ T.me.frame[hand].transposed()).to_quaternion()
    return s


def plant(s, side, yaw, heel, at):
    """Puts a foot where he stands. It turns on its ball, and the heel comes up over that."""
    a = math.radians(heel)
    ankle = Vector((0, BALL * (1 - math.cos(a)) + SOLE * math.sin(a), BALL * math.sin(a) + SOLE * math.cos(a)))
    ball = Vector((0, BALL, 0))
    s.turn["foot_" + side] = tilt(heel, yaw)
    s.ankle[side] = Vector((*at, 0)) + ball + tilt(0, yaw) @ (ankle - ball)


SNAP = lambda x: 1.0 if x >= 1 else 0.0        # there at once, and until then what was before
EVEN = lambda x: x                             # hardly moving, in a pose that is held
EASE = smooth                                  # starts and stops softly
DROP = lambda x: 1 - (1 - x) ** 3              # quickly at first, then slower and slower


def acted(*keys):
    """Poses at frames, each with how he gets there from the one before."""
    out = []
    for (f0, a, _), (f1, b, how) in zip(keys, keys[1:]):
        out += [a.mix(b, how((f - f0) / (f1 - f0))) for f in range(f0, f1)]
    return out + [keys[-1][1]]


def idle(T):
    # Light on his feet: the hips lead, chest and hands come after them.
    out = []
    for i in range(IDLE):
        w = lambda late, n=1: math.sin((i / IDLE * n - late) * math.tau)
        out.append(body(T, hips=(0.010 * w(0), -0.02 + 0.010 * w(0.1), -0.15 + 0.012 * w(0, 2)), pelvis=(4, 22 + 1.5 * w(0.05), 0),
                        chest=(13 + 1.2 * w(0.1, 2), 34 + 2.5 * w(0.12), 0), left=(-0.12 + 0.008 * w(0.2), 0.45 + 0.012 * w(0.25), 1.29 + 0.014 * w(0.18, 2)),
                        right=(0.16 + 0.008 * w(0.2), 0.24 + 0.010 * w(0.3), 1.25 + 0.014 * w(0.22, 2))))
    return out


def jab(T):
    g = body(T)
    return acted(
        (0, g, None),
        (1, body(T, hips=(0, -0.03, -0.17), pelvis=(4, 12, 0), chest=(12, 12, 0), left=(-0.17, 0.24, 1.24), right=(0.15, 0.25, 1.27)), SNAP),
        (2, body(T, hips=(0, -0.03, -0.18), pelvis=(4, 11, 0), chest=(12, 10, 0), left=(-0.18, 0.22, 1.23), right=(0.15, 0.25, 1.27)), EVEN),
        (3, body(T, hips=(0, 0.02, -0.18), pelvis=(6, 32, 0), chest=(12, 54, 3), head=(8, 6, 0), left=(-0.02, 0.95, 1.37), right=(0.20, 0.12, 1.25), back=(0.20, -0.33, 44, 22)), SNAP),
        (6, body(T, hips=(0, 0.025, -0.185), pelvis=(6, 31, 0), chest=(12, 52, 3), head=(8, 6, 0), left=(-0.02, 0.92, 1.36), right=(0.20, 0.12, 1.24), back=(0.20, -0.33, 44, 22)), EVEN),
        (8, body(T, hips=(0, 0.02, -0.19), pelvis=(5, 26, 0), chest=(15, 40, 0), left=(-0.12, 0.40, 1.23), right=(0.17, 0.22, 1.21), back=(0.20, -0.33, 40, 14)), DROP),
        (16, g, DROP))


def cross(T):
    g = body(T)
    low = dict(front=(-0.16, 0.34, -12, 0))
    return acted(
        (0, body(T, hips=(0, 0.02, -0.19), pelvis=(5, 28, 0), chest=(14, 42, 0), left=(-0.10, 0.44, 1.25), right=(0.20, 0.14, 1.22)), None),
        (1, body(T, hips=(0, -0.02, -0.19), pelvis=(4, 36, 0), chest=(12, 56, 0), left=(-0.08, 0.48, 1.31), right=(0.30, 0.02, 1.20)), SNAP),
        (2, body(T, hips=(0, -0.02, -0.20), pelvis=(4, 37, 0), chest=(12, 58, 0), left=(-0.08, 0.48, 1.31), right=(0.31, 0.00, 1.19)), EVEN),
        (3, body(T, hips=(0, 0.09, -0.15), pelvis=(6, -18, 0), chest=(12, -34, -2), head=(8, 0, 0), left=(-0.21, 0.20, 1.25), right=(0.03, 1.05, 1.36), back=(0.20, -0.50, 22, 42), **low), SNAP),
        (7, body(T, hips=(0, 0.10, -0.155), pelvis=(6, -16, 0), chest=(12, -31, -2), head=(8, 0, 0), left=(-0.21, 0.20, 1.24), right=(0.03, 1.02, 1.35), back=(0.20, -0.50, 22, 42), **low), EVEN),
        (9, body(T, hips=(0, 0.07, -0.22), pelvis=(6, 4, 0), chest=(16, 4, 0), left=(-0.15, 0.38, 1.22), right=(0.17, 0.36, 1.20), back=(0.20, -0.33, 32, 28), **low), DROP),
        (17, g, DROP))


def palms(T):
    g = body(T)
    return acted(
        (0, body(T, hips=(0, 0.04, -0.22), pelvis=(6, 8, 0), chest=(16, 10, 0), left=(-0.15, 0.34, 1.18), right=(0.18, 0.26, 1.16)), None),
        (2, body(T, hips=(0, -0.10, -0.27), pelvis=(8, 24, 0), chest=(20, 32, 0), head=(4, 4, 0), left=(-0.03, 0.17, 1.04), right=(0.20, 0.04, 1.02), palms=True), EASE),
        (4, body(T, hips=(0, -0.12, -0.28), pelvis=(8, 26, 0), chest=(21, 36, 0), head=(4, 4, 0), left=(-0.01, 0.14, 1.02), right=(0.21, 0.01, 1.00), palms=True), EVEN),
        (5, body(T, hips=(0, 0.17, -0.19), pelvis=(9, 4, 0), chest=(16, 0, 0), head=(6, 0, 0), left=(-0.09, 0.94, 1.27), right=(0.09, 0.94, 1.22), front=(-0.16, 0.38, -12, 0), back=(0.20, -0.52, 24, 44), palms=True), SNAP),
        (12, body(T, hips=(0, 0.18, -0.20), pelvis=(9, 4, 0), chest=(17, 2, 0), head=(6, 0, 0), left=(-0.10, 0.92, 1.25), right=(0.10, 0.92, 1.20), front=(-0.16, 0.38, -12, 0), back=(0.20, -0.52, 24, 44), palms=True), EVEN),
        (16, body(T, hips=(0, 0.08, -0.27), pelvis=(8, 14, 0), chest=(22, 20, 0), left=(-0.16, 0.44, 1.12), right=(0.20, 0.30, 1.06), front=(-0.16, 0.36, -12, 0), back=(0.20, -0.34, 34, 24)), DROP),
        (30, g, DROP))


def tilt_kick(T):
    """A crescent with the back leg, from low outside to head height across him. The leg sweeps it in two frames, straight
    all the way, and stays up there."""
    hip = T.me.hip
    arc = lambda up, x, long=1.02: (x, -0.05 + long * math.cos(math.radians(up)), hip - 0.09 + long * math.sin(math.radians(up)))
    g = body(T)
    up = lambda swing, high, turn: body(T, hips=(-0.08, -0.02, -0.09), pelvis=(-14 * high, 4 - 42 * high, 7 * high), chest=(4 - 12 * high, 18 - 26 * high, 5 * high),
                                        head=(8, 2, 0), left=(-0.24, 0.32, 1.35), right=(0.46, 0.04, 1.08), front=(-0.16, 0.31, -12 - turn, 4), kick=swing, toes=30)
    return acted(
        (0, g, None),
        (1, body(T, hips=(-0.03, 0.09, -0.17), pelvis=(9, 28, 0), chest=(19, 44, 0), head=(6, 4, 0), left=(-0.12, 0.54, 1.33), right=(0.38, 0.02, 1.08), back=(0.20, -0.33, 34, 44)), SNAP),
        (4, body(T, hips=(-0.04, 0.12, -0.17), pelvis=(10, 30, 0), chest=(20, 48, 0), head=(6, 4, 0), left=(-0.12, 0.57, 1.34), right=(0.39, 0.00, 1.07), back=(0.20, -0.33, 34, 54)), EVEN),
        (5, body(T, hips=(-0.07, 0.03, -0.09), pelvis=(0, 12, 2), chest=(8, 22, 0), left=(-0.19, 0.40, 1.34), right=(0.40, 0.04, 1.06), kick=(0.27, 0.13, 0.44), toes=34), SNAP),
        (6, up(arc(-30, 0.26), 0.25, 10), SNAP),
        (7, up(arc(4, 0.09), 0.65, 24), SNAP),
        (8, up(arc(33, -0.08), 1.0, 34), SNAP),
        (12, up(arc(31, -0.10), 1.0, 36), EVEN),
        (15, body(T, hips=(-0.06, 0.02, -0.12), pelvis=(-2, -8, 3), chest=(12, 8, 0), left=(-0.18, 0.38, 1.28), right=(0.40, 0.08, 1.10), front=(-0.16, 0.31, -26, 0), kick=(0.12, 0.20, 0.50), toes=24), DROP),
        (18, body(T, hips=(0, -0.02, -0.27), pelvis=(8, 16, 0), chest=(22, 24, 0), left=(-0.15, 0.40, 1.14), right=(0.20, 0.22, 1.08), back=(0.20, -0.33, 38, 22)), EASE),
        (28, g, DROP))


def smash(T):
    """The big straight. He sits back over his back leg, turned right away, and his whole length goes into it."""
    g = body(T)
    out = lambda x, k: body(T, hips=(0, 0.31 + 0.01 * k, -0.26 - 0.01 * k), pelvis=(10, -28, 0), chest=(15, -58 + 3 * k, -2), head=(6, 0, 0),
                            left=(-0.36, 0.14, 1.16), right=(0.02, x, 1.27), front=(-0.16, 0.66, -10, 0), back=(0.22, -0.56, 18, 50))
    return acted(
        (0, g, None),
        (4, body(T, hips=(0.02, -0.22, -0.26), pelvis=(4, 56, 0), chest=(6, 84, 0), head=(8, 10, 0), left=(-0.03, 0.42, 1.38), right=(0.30, -0.44, 1.38), front=(-0.16, 0.40, -4, 0), back=(0.20, -0.42, 62, 0)), DROP),
        (13, body(T, hips=(0.02, -0.26, -0.30), pelvis=(4, 60, 0), chest=(6, 92, 0), head=(8, 10, 0), left=(-0.03, 0.40, 1.36), right=(0.28, -0.50, 1.36), front=(-0.16, 0.40, -4, 0), back=(0.20, -0.42, 66, 0)), EVEN),
        (14, out(1.24, 0), SNAP),
        (28, out(1.20, 1), EVEN),
        (33, body(T, hips=(0, 0.18, -0.30), pelvis=(9, 0, 0), chest=(21, 0, 0), left=(-0.18, 0.44, 1.14), right=(0.20, 0.44, 1.08), front=(-0.16, 0.54, -12, 0), back=(0.20, -0.38, 30, 34)), DROP),
        (46, g, DROP))


def walk(T):
    """Behind his guard, one stride. What his feet do is worked out in the fight, for any speed."""
    out = []
    for i in range(STRIDE):
        w = lambda late, n=1: math.cos((i / STRIDE * n - late) * math.tau)
        # The left foot comes down at 0. The hips go with it, and he is lowest then.
        out.append(body(T, hips=(-0.018 * w(0.28), 0.02, -0.10 - 0.016 * w(0.02, 2)), pelvis=(6, 14 + 9 * w(0.04), 2.0 * w(0.28)), chest=(12 + 1.5 * w(0.1, 2), 26 - 5 * w(0.10), -1.5 * w(0.28)),
                        head=(7, 3, 0), left=(-0.13 - 0.012 * w(0.1), 0.45 - 0.035 * w(0.14), 1.32 - 0.014 * w(0.12, 2)), right=(0.17, 0.27 + 0.030 * w(0.14), 1.27 - 0.014 * w(0.16, 2))))
    return out


def skid(T):
    """Side on against the slide, the leg in front long and the weight on the one behind."""
    g = body(T)
    at = lambda k: body(T, hips=(0, -0.15 + 0.02 * k, -0.29 + 0.02 * k), pelvis=(-15, 42, 0), chest=(-5 + 4 * k, 56 - 4 * k, -3), head=(8, 6, 0), left=(-0.20, 0.54, 1.22), right=(0.40, -0.10, 1.10),
                        front=(-0.15, 0.50, -4, 0), back=(0.21, -0.27, 56, 10))
    return acted((0, at(0), None), (7, at(1), EVEN), (15, g, DROP))


def dash_attack(T):
    """A fist from the hip with the whole back behind it. The foot in front comes down with it and stays there."""
    g = body(T)
    coil = lambda k: body(T, hips=(0, -0.02, -0.27 - 0.02 * k), pelvis=(15, 38 + 3 * k, 0), chest=(26, 68 + 6 * k, 0), head=(6, 6, 0), left=(-0.10, 0.52, 1.24), right=(0.34, -0.08, 0.98 - 0.02 * k),
                          back=(0.18, -0.52, 26, 46), off={"l": (-0.13, 0.34, 0.26, 4)})
    hit = lambda k: body(T, hips=(0, 0.14 - 0.02 * k, -0.33 + 0.03 * k), pelvis=(15 - 3 * k, -24, 0), chest=(22 - 8 * k, -54 - 4 * k, -3), head=(5, 0, 0), left=(-0.30, 0.16, 1.12), right=(0.02 - 0.05 * k, 0.93 - 0.06 * k, 1.08 + 0.24 * k),
                         front=(-0.15, 0.36, -8, 0), back=(0.21, -0.66, 18, 54))
    return acted(
        (0, body(T, hips=(0, 0.02, -0.16), pelvis=(13, 16, 0), chest=(20, 30, 0), back=(0.18, -0.46, 22, 36)), None),
        (1, coil(0), SNAP), (5, coil(1), EVEN), (6, hit(0), SNAP), (9, hit(0.15), EVEN), (16, hit(1), EASE),
        (21, body(T, hips=(0, 0.02, -0.28), pelvis=(9, 8, 0), chest=(21, 12, 0), left=(-0.17, 0.42, 1.14), right=(0.20, 0.40, 1.12), back=(0.20, -0.40, 32, 32)), DROP),
        (34, g, DROP))


def crouch(T):
    g = lambda k: body(T, hips=(0, -0.04, -0.44 - 0.008 * k), pelvis=(14, 26, 0), chest=(34 + k, 34, 0), head=(6, 4, 0), left=(-0.15, 0.50, 1.02 - 0.008 * k), right=(0.18, 0.32, 0.94 - 0.008 * k),
                       front=(-0.20, 0.30, -16, 0), back=(0.23, -0.30, 42, 28))
    return [g(math.sin(i / IDLE * math.tau)) for i in range(IDLE)]


def jump_squat(T):
    """All the way down at once, held, and long on the last frame before he is off."""
    low = lambda k: body(T, hips=(0, -0.05, -0.42 - 0.02 * k), pelvis=(20, 14, 0), chest=(44, 16, 0), head=(4, 2, 0), left=(-0.33, 0.17, 0.84), right=(0.37, 0.09, 0.82), front=(-0.16, 0.22, -12, 8), back=(0.20, -0.22, 30, 20))
    return acted((0, low(0), None), (3, low(1), EVEN), (4, body(T, hips=(0, 0.03, -0.03), pelvis=(6, 6, 0), chest=(4, 4, 0), head=(-4, 0, 0), left=(-0.28, 0.40, 1.44), right=(0.32, 0.30, 1.36), front=(-0.13, 0.10, -8, 48), back=(0.16, -0.14, 16, 56)), SNAP),
                 (5, body(T, hips=(0, 0.04, 0.0), pelvis=(6, 6, 0), chest=(2, 2, 0), head=(-6, 0, 0), left=(-0.26, 0.42, 1.54), right=(0.33, 0.24, 1.36), front=(-0.13, 0.10, -8, 56), back=(0.16, -0.14, 16, 62)), EVEN))


# Jumps go by how fast he rises: leaving the ground at 0, over the top at 20, falling as fast as he left at 40.
UPRIGHT = dict(hips=(0, 0, 0))


def falling(T, pelvis=(4, 14, 0)):
    """Long again, a leg reaching for the ground, arms out over it."""
    return body(T, **UPRIGHT, pelvis=pelvis, chest=(pelvis[0] + 6, 18, 0), head=(12, 4, 0), left=(-0.44, 0.26, 1.46), right=(0.46, 0.14, 1.40), off={"l": (-0.14, 0.26, 0.17, 8), "r": (0.16, -0.20, 0.28, 48)})


def jump_ahead(T):
    """A leap: one knee driven through, the other leg long behind it."""
    up = lambda k: body(T, **UPRIGHT, pelvis=(17 - 2 * k, -6, 0), chest=(13 - k, -24, 0), head=(2, 0, 0), left=(-0.20, 0.54, 1.56 - 0.03 * k), right=(0.38, -0.10, 1.04), off={"l": (-0.11, -0.52 + 0.05 * k, 0.22 + 0.04 * k, 62), "r": (0.13, 0.36, 0.60, 26)})
    top = lambda k: body(T, **UPRIGHT, pelvis=(15 - 4 * k, 6, 0), chest=(25 - 4 * k, 4, 0), head=(6, 0, 0), left=(-0.36, 0.42, 1.32), right=(0.38, 0.26, 1.24), off={"l": (-0.13, -0.22, 0.50, 56), "r": (0.14, 0.24, 0.58, 30)})
    return acted((0, up(0), None), (10, up(1), EVEN), (18, top(0), EASE), (25, top(1), EVEN), (36, falling(T, (8, 10, 0)), EASE), (40, falling(T, (8, 10, 0)), EVEN))


def jump_back(T):
    """Away from somebody he keeps his guard and his eyes on: hips first, knees drawn up between them."""
    up = lambda k: body(T, **UPRIGHT, pelvis=(-17 + 2 * k, 20, 0), chest=(4 + 2 * k, 30, 0), head=(9, 4, 0), left=(-0.14, 0.50, 1.36), right=(0.22, 0.32, 1.26), off={"l": (-0.13, 0.40, 0.32 + 0.05 * k, 30), "r": (0.15, 0.10, 0.12 + 0.03 * k, 66)})
    top = lambda k: body(T, **UPRIGHT, pelvis=(-13 + 5 * k, 20, 0), chest=(17, 30, 0), head=(9, 4, 0), left=(-0.16, 0.50, 1.32), right=(0.24, 0.32, 1.22), off={"l": (-0.14, 0.42, 0.62, 18), "r": (0.15, 0.26, 0.44, 40)})
    return acted((0, up(0), None), (10, up(1), EVEN), (18, top(0), EASE), (25, top(1), EVEN), (36, falling(T, (-2, 20, 0)), EASE), (40, falling(T, (-2, 20, 0)), EVEN))


def jump_up(T):
    """Straight up: as long as he is, one arm thrown after it and one knee up."""
    up = lambda k: body(T, **UPRIGHT, pelvis=(0, 0, 0), chest=(-5 + k, -14, 0), head=(-6, 0, 0), left=(-0.22, 0.36, 1.74 - 0.03 * k), right=(0.38, 0.04, 1.02), off={"l": (-0.10, -0.12, 0.09 + 0.03 * k, 74), "r": (0.13, 0.26, 0.48, 44)})
    top = lambda k: body(T, **UPRIGHT, pelvis=(4, 8, 0), chest=(15, 8, 0), head=(9, 2, 0), left=(-0.40, 0.36, 1.36), right=(0.42, 0.24, 1.28), off={"l": (-0.13, 0.00, 0.40, 50), "r": (0.14, 0.22, 0.52, 32)})
    return acted((0, up(0), None), (10, up(1), EVEN), (18, top(0), EASE), (25, top(1), EVEN), (36, falling(T), EASE), (40, falling(T), EVEN))


def fast_fall(T):
    return [body(T, **UPRIGHT, pelvis=(2, 8, 0), chest=(4, 8, 0), head=(16, 2, 0), left=(-0.46, 0.08, 1.70), right=(0.48, 0.00, 1.60), off={"l": (-0.09, 0.06, 0.09, 34), "r": (0.11, -0.10, 0.17, 54)})] * 2


def flip(T):
    """The second jump, once round (the fight turns him). Small as soon as he can be, and open again on the way out."""
    ball = body(T, **UPRIGHT, pelvis=(18, 0, 0), chest=(62, 0, 0), head=(74, 0, 0), left=(-0.21, 0.46, 0.86), right=(0.21, 0.46, 0.86), off={"l": (-0.11, 0.20, 0.52, 40), "r": (0.11, 0.16, 0.50, 44)})
    return acted((0, body(T, **UPRIGHT, pelvis=(2, 0, 0), chest=(6, 0, 0), head=(4, 0, 0), left=(-0.30, 0.36, 1.58), right=(0.30, 0.36, 1.54), off={"l": (-0.11, 0.04, 0.26, 50), "r": (0.12, 0.16, 0.36, 40)}), None),
                 (4, ball, DROP), (13, ball, EVEN), (22, falling(T), EASE))


def land(T):
    """Flat in it on the first frame, held, and up slowly."""
    low = lambda k: body(T, hips=(0, -0.05, -0.41 + 0.02 * k), pelvis=(15, 20, 0), chest=(33 - 2 * k, 24, 0), head=(6, 4, 0), left=(-0.34, 0.40, 1.02 - 0.02 * k), right=(0.36, 0.24, 0.98 - 0.02 * k),
                         front=(-0.20, 0.27, -14, 0), back=(0.23, -0.29, 40, 24))
    return acted((0, low(0), None), (3, low(1), EVEN), (14, body(T), DROP))


def low_kick(T):
    """Flat along the floor from a crouch, and straight back into one."""
    low = lambda k: body(T, hips=(0, -0.06, -0.42 - 0.02 * k), pelvis=(8, 24, 0), chest=(26, 34, 0), head=(6, 4, 0), left=(-0.14, 0.46, 1.04), right=(0.20, 0.28, 0.94), front=(-0.17, 0.16, -20, 6), kick=(0.17, 0.06 + 0.04 * k, 0.24), toes=20)
    out = lambda k: body(T, hips=(0, 0.02, -0.48), pelvis=(-14, -12, 0), chest=(6, -4, -4), head=(8, 0, 0), left=(-0.18, 0.40, 0.98), right=(0.42, -0.02, 0.80), front=(-0.15, 0.08, -34, 26), kick=(0.05, 0.87 - 0.02 * k, 0.14), toes=16)
    g = body(T)
    return acted((0, low(0), None), (5, low(1), EVEN), (6, out(0), SNAP), (9, out(1), EVEN),
                 (14, body(T, hips=(0, -0.04, -0.40), pelvis=(12, 24, 0), chest=(30, 32, 0), head=(6, 4, 0), left=(-0.15, 0.46, 1.02), right=(0.18, 0.30, 0.94), front=(-0.17, 0.24, -14, 0), back=(0.22, -0.30, 40, 26)), DROP), (25, g, EASE))


def uppercut(T):
    """Up from the floor through the whole of him, and he stays under it, on his toes."""
    g = body(T)
    coil = lambda k: body(T, hips=(0.02, -0.06, -0.44 - 0.03 * k), pelvis=(12, 46, 0), chest=(32, 70 + 5 * k, 6), head=(0, 6, 0), left=(0.08, 0.48, 1.12), right=(0.36, 0.13, 0.66 - 0.03 * k), front=(-0.17, 0.26, -10, 0), back=(0.21, -0.28, 48, 26))
    up = lambda y, k: body(T, hips=(0, 0.06, 0.0 - 0.01 * k), pelvis=(-3, -20, 0), chest=(-12 - 3 * k, -44 - 4 * k, 0), head=(-34, 0, 0), left=(-0.30, 0.22, 1.12), right=(0.06, y, 2.14), front=(-0.13, 0.16, -8, 34), back=(0.17, -0.24, 16, 58))
    return acted((0, g, None), (3, coil(0), DROP), (7, coil(1), EVEN), (8, up(0.42, 0), SNAP), (16, up(0.02, 1), EASE), (22, up(-0.02, 1), EVEN),
                 (28, body(T, hips=(0, -0.02, -0.30), pelvis=(8, 10, 0), chest=(24, 14, 0), left=(-0.17, 0.42, 1.12), right=(0.20, 0.40, 1.12), back=(0.20, -0.33, 34, 24)), DROP), (42, g, DROP))


def sweep(T):
    """Down on one leg, the other straight out along the floor. The fight takes him round on it, front and back."""
    g = body(T)
    coil = lambda k: body(T, hips=(0, -0.04, -0.42 - 0.03 * k), pelvis=(10, 36, 0), chest=(30, 58 + 4 * k, 0), head=(4, 6, 0), left=(-0.14, 0.44, 1.00), right=(0.26, 0.16, 0.92), front=(-0.12, 0.14, -14, 8), back=(0.20, -0.26, 46, 30))
    out = body(T, hips=(0, -0.04, -0.50), pelvis=(-6, 0, 0), chest=(16, 0, 0), head=(6, 0, 0), left=(-0.44, 0.20, 0.96), right=(0.44, 0.16, 0.92), front=(0.0, -0.14, 0, 26), kick=(0.05, 0.86, 0.15), toes=20)
    return acted((0, g, None), (3, coil(0), DROP), (6, coil(1), EVEN), (7, out, SNAP), (18, out, EVEN),
                 (25, body(T, hips=(0, -0.04, -0.38), pelvis=(10, 20, 0), chest=(28, 26, 0), left=(-0.17, 0.44, 1.02), right=(0.20, 0.30, 0.98), back=(0.21, -0.32, 38, 24)), DROP), (44, g, DROP))


def handstand(T):
    """The up kick on his hands. All of it upright here: the fight turns him over, and round."""
    tuck = lambda k: body(T, hips=(0, 0, -0.10), pelvis=(6, 0, 0), chest=(18 - 4 * k, 0, 0), head=(-4, 0, 0), left=(-0.23, 0.12, 1.95), right=(0.23, 0.12, 1.95), palms=True, off={"l": (-0.11, 0.24, 0.52, 34), "r": (0.12, 0.08, 0.44, 40)})
    split = lambda k: body(T, hips=(0, 0, 0.02), pelvis=(0, 0, 0), chest=(-4, 0, 0), head=(-28, 0, 0), left=(-0.25, 0.04, 1.97), right=(0.25, 0.04, 1.97), palms=True, off={"l": (-0.08, 0.65, 0.34 - 0.02 * k, 40), "r": (0.08, -0.65, 0.34 - 0.02 * k, 50)})
    return acted((0, tuck(0), None), (5, tuck(1), EVEN), (6, split(0), SNAP), (14, split(1), EVEN),
                 (19, body(T, hips=(0, 0, -0.08), pelvis=(10, 12, 0), chest=(26, 16, 0), head=(6, 2, 0), left=(-0.32, 0.38, 1.36), right=(0.36, 0.30, 1.26), off={"l": (-0.13, 0.26, 0.30, 16), "r": (0.17, -0.06, 0.28, 44)}), DROP),
                 (24, body(T, hips=(0, -0.03, -0.32), pelvis=(10, 20, 0), chest=(26, 26, 0), left=(-0.17, 0.42, 1.08), right=(0.20, 0.30, 1.02), back=(0.20, -0.32, 38, 22)), EASE), (30, body(T), DROP))


def side_kick(T):
    """Out of the hip, straight, and he lies back on it for as long as it lasts."""
    out = lambda k: body(T, hips=(0, -0.06, 0), pelvis=(-17 + 3 * k, 26, 4), chest=(1 + 4 * k, 28, 4), head=(9, 4, 0), left=(-0.20, 0.42, 1.34), right=(0.38, 0.08, 1.10), off={"l": (-0.05, 1.02 - 0.04 * k, 1.00 - 0.03 * k, 12), "r": (0.13, 0.04, 0.50, 60)})
    return acted((0, body(T, **UPRIGHT, pelvis=(4, 18, 0), chest=(20, 26, 0), head=(8, 4, 0), left=(-0.17, 0.44, 1.26), right=(0.24, 0.30, 1.16), off={"l": (-0.09, 0.32, 0.66, 30), "r": (0.14, 0.02, 0.44, 56)}), None),
                 (3, body(T, **UPRIGHT, pelvis=(0, 24, 0), chest=(16, 30, 0), head=(8, 4, 0), left=(-0.17, 0.44, 1.28), right=(0.26, 0.26, 1.14), off={"l": (-0.08, 0.36, 0.74, 24), "r": (0.14, 0.00, 0.46, 58)}), EVEN),
                 (4, out(0), SNAP), (24, out(1), EVEN), (30, falling(T), DROP), (38, falling(T), EVEN))


def push(T):
    """Both palms, the whole of him behind them."""
    coil = lambda k: body(T, **UPRIGHT, pelvis=(-6, 16, 0), chest=(4 - 3 * k, 26 + 4 * k, 0), head=(8, 4, 0), left=(0.02, 0.16, 1.10), right=(0.25, 0.02, 1.06), palms=True, off={"l": (-0.12, 0.26, 0.50, 34), "r": (0.14, 0.02, 0.40, 54)})
    out = lambda k: body(T, **UPRIGHT, pelvis=(25 - 3 * k, -4, 0), chest=(31 - 4 * k, 0, 0), head=(5, 0, 0), left=(-0.09, 0.82 - 0.03 * k, 1.25), right=(0.09, 0.82 - 0.03 * k, 1.21), palms=True, off={"l": (-0.11, -0.58, 0.32, 62), "r": (0.13, -0.40, 0.56, 62)})
    return acted((0, coil(0), None), (7, coil(1), EVEN), (8, out(0), SNAP), (18, out(1), EVEN), (26, falling(T), DROP), (38, falling(T), EVEN))


def back_kick(T):
    """Heel first, straight back, looking at it over his shoulder."""
    coil = lambda k: body(T, **UPRIGHT, pelvis=(16 + 3 * k, 10, 0), chest=(38, 0, 0), head=(20, -50, 0), left=(-0.22, 0.38, 1.14), right=(0.24, 0.38, 1.08), off={"l": (-0.10, 0.28, 0.66, 30), "r": (0.13, 0.20, 0.52, 44)})
    out = lambda k: body(T, hips=(0, 0.05, 0), pelvis=(52 - 5 * k, -10, 0), chest=(42 - 4 * k, -26, 0), head=(20, -76, 0), left=(-0.24, 0.52, 1.14), right=(0.28, 0.56, 1.04), off={"l": (-0.08, -1.03 + 0.03 * k, 1.10 - 0.06 * k, 4), "r": (0.13, 0.10, 0.44, 50)})
    return acted((0, coil(0), None), (5, coil(1), EVEN), (6, out(0), SNAP), (16, out(1), EVEN), (24, falling(T), DROP), (36, falling(T), EVEN))


def over_back(T):
    """Both feet over his head. The fight turns him over with them."""
    coil = body(T, **UPRIGHT, pelvis=(-4, 0, 0), chest=(22, 0, 0), head=(20, 0, 0), left=(-0.28, 0.36, 1.10), right=(0.28, 0.36, 1.10), off={"l": (-0.11, 0.34, 0.58, 30), "r": (0.11, 0.30, 0.54, 34)})
    out = lambda k: body(T, **UPRIGHT, pelvis=(-6, 0, 0), chest=(-4, 0, 0), head=(4, 0, 0), left=(-0.42, 0.16, 1.20), right=(0.42, 0.16, 1.20), off={"l": (-0.07, 0.12, 0.04, 54), "r": (0.09, 0.26, 0.10, 46)})
    return acted((0, coil, None), (4, coil, EVEN), (5, out(0), SNAP), (12, out(1), EVEN), (18, body(T, **UPRIGHT, pelvis=(8, 0, 0), chest=(34, 0, 0), head=(28, 0, 0), left=(-0.32, 0.38, 1.16), right=(0.32, 0.38, 1.14), off={"l": (-0.12, 0.22, 0.48, 36), "r": (0.12, 0.12, 0.42, 44)}), EASE),
                 (26, falling(T), EASE), (34, falling(T), EVEN))


def stomp(T):
    """Knees to his chest, held, and both heels down."""
    coil = lambda k: body(T, **UPRIGHT, pelvis=(4, 0, 0), chest=(26 + 4 * k, 0, 0), head=(34, 0, 0), left=(-0.44, 0.18, 1.58 + 0.04 * k), right=(0.44, 0.18, 1.58 + 0.04 * k), off={"l": (-0.10, 0.22, 0.64 + 0.03 * k, 14), "r": (0.10, 0.20, 0.62 + 0.03 * k, 14)})
    out = lambda k: body(T, **UPRIGHT, pelvis=(0, 0, 0), chest=(-3, 0, 0), head=(26, 0, 0), left=(-0.46, 0.10, 1.44 + 0.08 * k), right=(0.46, 0.10, 1.44 + 0.08 * k), off={"l": (-0.06, 0.06, 0.08, 6), "r": (0.07, 0.03, 0.10, 10)})
    return acted((0, coil(0), None), (11, coil(1), EVEN), (12, out(0), SNAP), (23, out(1), EVEN), (32, falling(T), DROP), (44, falling(T), EVEN))


# --- electric ones. On the ground and off it he does the same with his arms.

def legs(air, ground, off):
    return dict(UPRIGHT, off=off) if air else ground


def throw(air):
    def made(T):
        g = falling(T) if air else body(T)
        coil = lambda k: body(T, pelvis=(0, 44, 0), chest=(3, 74 + 5 * k, 4), head=(8, 8, 0), left=(-0.10, 0.52, 1.38), right=(0.36, -0.12, 1.30 + 0.02 * k),
                              **legs(air, dict(hips=(0.01, -0.16, -0.22 - 0.02 * k), front=(-0.16, 0.36, -6, 0), back=(0.20, -0.36, 54, 0)), {"l": (-0.13, 0.30, 0.46, 28), "r": (0.15, -0.10, 0.36, 56)}))
        out = lambda k: body(T, pelvis=(9, -16, 0), chest=(13, -34 + 3 * k, -2), head=(7, 0, 0), left=(-0.32, 0.14, 1.14), right=(0.03, 0.96 - 0.03 * k, 1.40), palms=True,
                             **legs(air, dict(hips=(0, 0.14, -0.20 - 0.01 * k), front=(-0.16, 0.44, -10, 0), back=(0.21, -0.48, 22, 46)), {"l": (-0.12, 0.16, 0.26, 40), "r": (0.14, -0.46, 0.34, 62)}))
        low = [] if air else [(23, body(T, hips=(0, 0.04, -0.27), pelvis=(8, 8, 0), chest=(20, 12, 0), left=(-0.17, 0.42, 1.14), right=(0.20, 0.36, 1.12), front=(-0.16, 0.38, -12, 0), back=(0.20, -0.36, 32, 28)), DROP)]
        return acted((0, g, None), (3, coil(0), DROP), (11, coil(1), EVEN), (12, out(0), SNAP), (18, out(1), EVEN), *low, (36, g, DROP))
    return made


def discharge(air):
    """All of it drawn in, and let go in every direction."""
    def made(T):
        g = falling(T) if air else body(T)
        coil = lambda k: body(T, pelvis=(14, 8, 0), chest=(40 + 4 * k, 8, 0), head=(40, 4, 0), left=(0.05, 0.36, 1.12 - 0.02 * k), right=(-0.02, 0.40, 1.02 - 0.02 * k),
                              **legs(air, dict(hips=(0, -0.05, -0.36 - 0.03 * k), front=(-0.17, 0.22, -14, 0), back=(0.20, -0.24, 34, 18)), {"l": (-0.10, 0.20, 0.56, 36), "r": (0.11, 0.12, 0.50, 44)}))
        out = lambda k: body(T, pelvis=(-4, 0, 0), chest=(-17 + 3 * k, 0, 0), head=(-24 + 4 * k, 0, 0), left=(-0.66, 0.06, 1.44 - 0.04 * k), right=(0.66, 0.06, 1.44 - 0.04 * k), palms=False,
                             **legs(air, dict(hips=(0, 0.02, -0.06), front=(-0.25, 0.16, -22, 0), back=(0.27, -0.16, 30, 16)), {"l": (-0.27, 0.02, 0.18, 46), "r": (0.27, -0.10, 0.22, 52)}))
        low = [] if air else [(33, body(T, hips=(0, -0.03, -0.30), pelvis=(8, 14, 0), chest=(25, 20, 0), left=(-0.20, 0.42, 1.10), right=(0.24, 0.32, 1.06), front=(-0.20, 0.26, -14, 0), back=(0.23, -0.28, 36, 20)), DROP)]
        return acted((0, g, None), (4, coil(0), DROP), (13, coil(1), EVEN), (14, out(0), SNAP), (26, out(1), EVEN), *low, (50, g, DROP))
    return made


def spear(T, twist=0, back=0.0):
    """Laid out along the way he goes, a fist first."""
    return lambda k: body(T, hips=(0, -back * (0.6 + 0.4 * k), 0), pelvis=(68 - 3 * k, 0, 0), chest=(76 - 5 * k, -twist, 0), head=(28, 0, 0), left=(-0.26, 0.10, 1.00), right=(0.08, 1.30, 1.24), off={"l": (-0.08, -0.90, 0.76, 66), "r": (0.10, -0.78, 0.56, 60)})


def rush(T):
    coil = lambda k: body(T, hips=(0, -0.14, -0.36 - 0.03 * k), pelvis=(26, 20, 0), chest=(44, 34, 0), head=(8, 6, 0), left=(-0.14, 0.44, 1.02), right=(0.32, -0.02, 0.92), front=(-0.16, 0.28, -10, 0), back=(0.19, -0.46, 26, 42))
    out = spear(T)
    return acted((0, coil(0), None), (9, coil(1), EVEN), (10, out(0), SNAP), (22, out(1), EVEN), (30, falling(T, (14, 8, 0)), DROP), (40, falling(T), EVEN))


def lance(T):
    coil = lambda k: body(T, **UPRIGHT, pelvis=(14, 34, 0), chest=(18, 66 + 5 * k, 0), head=(12, 8, 0), left=(-0.08, 0.52, 1.36), right=(0.34, -0.10, 1.22), off={"l": (-0.12, 0.30, 0.54, 30), "r": (0.14, -0.20, 0.46, 58)})
    out = spear(T, 24, 0.12)
    return acted((0, coil(0), None), (6, coil(1), EVEN), (7, out(0), SNAP), (17, out(1), EVEN), (24, falling(T, (14, 8, 0)), DROP), (32, falling(T), EVEN))


def rise(T):
    """One fist up and all of him in line under it, then thrown open as it bursts."""
    up = lambda k: body(T, **UPRIGHT, pelvis=(0, -6, 0), chest=(-5, -22, 0), head=(-22, 0, 0), left=(-0.27, 0.08, 0.92), right=(0.09, 0.08, 2.18), off={"l": (-0.08, -0.06, 0.08, 72), "r": (0.11, 0.16, 0.38, 56)})
    burst = lambda k: body(T, **UPRIGHT, pelvis=(-4, 0, 0), chest=(-14 + 3 * k, 0, 0), head=(-20, 0, 0), left=(-0.68, 0.08, 1.68 - 0.05 * k), right=(0.68, 0.08, 1.68 - 0.05 * k), off={"l": (-0.27, -0.06, 0.18, 54), "r": (0.27, 0.06, 0.26, 50)})
    return acted((0, body(T, hips=(0, -0.05, -0.44), pelvis=(16, 20, 0), chest=(38, 30, 0), head=(0, 4, 0), left=(-0.28, 0.24, 0.84), right=(0.32, 0.12, 0.76), front=(-0.16, 0.22, -12, 10), back=(0.19, -0.22, 32, 26)), None),
                 (3, body(T, hips=(0, -0.05, -0.46), pelvis=(16, 22, 0), chest=(39, 34, 0), head=(0, 4, 0), left=(-0.28, 0.24, 0.82), right=(0.32, 0.10, 0.74), front=(-0.16, 0.22, -12, 10), back=(0.19, -0.22, 32, 26)), EVEN),
                 (4, up(0), SNAP), (16, up(1), EVEN), (18, burst(0), DROP), (30, burst(1), EVEN), (40, falling(T), EASE), (44, falling(T), EVEN))


def spin(T):
    """Arms wide, legs together: the fight turns him three times."""
    out = lambda k: body(T, **UPRIGHT, pelvis=(0, 0, 0), chest=(2, 0, 0), head=(6, 0, 0), left=(-0.84, 0.05, 1.45), right=(0.84, 0.05, 1.45), off={"l": (-0.07, -0.04, 0.09, 66), "r": (0.09, 0.18, 0.36, 50)})
    coil = body(T, **UPRIGHT, pelvis=(4, 20, 0), chest=(14, 44, 0), head=(8, 10, 0), left=(0.02, 0.32, 1.24), right=(0.02, 0.36, 1.14), off={"l": (-0.10, 0.08, 0.34, 48), "r": (0.12, 0.16, 0.42, 46)})
    return acted((0, coil, None), (3, coil, EVEN), (4, out(0), SNAP), (20, out(1), EVEN), (27, falling(T), DROP), (34, falling(T), EVEN))


def arc(T):
    """Over backwards from flight, his heels drawing the circle."""
    coil = body(T, **UPRIGHT, pelvis=(-4, 0, 0), chest=(20, 0, 0), head=(12, 0, 0), left=(-0.32, 0.34, 1.16), right=(0.32, 0.34, 1.16), off={"l": (-0.10, 0.36, 0.54, 26), "r": (0.10, 0.34, 0.50, 28)})
    out = lambda k: body(T, **UPRIGHT, pelvis=(-10, 0, 0), chest=(-20, 0, 0), head=(-8, 0, 0), left=(-0.62, 0.08, 1.46), right=(0.62, 0.08, 1.46), off={"l": (-0.07, 0.32, 0.10, 44), "r": (0.09, 0.46, 0.16, 36)})
    return acted((0, coil, None), (4, coil, EVEN), (5, out(0), SNAP), (14, out(1), EVEN), (20, body(T, **UPRIGHT, pelvis=(6, 0, 0), chest=(26, 0, 0), head=(20, 0, 0), left=(-0.40, 0.34, 1.24), right=(0.40, 0.34, 1.22), off={"l": (-0.12, 0.20, 0.44, 36), "r": (0.12, 0.10, 0.38, 44)}), EASE), (28, falling(T), EASE), (32, falling(T), EVEN))


def drop(T):
    """One heel, straight down, the other knee against his chest."""
    coil = lambda k: body(T, **UPRIGHT, pelvis=(-6, 0, 0), chest=(22 + 4 * k, 0, 0), head=(32, 0, 0), left=(-0.40, 0.22, 1.64 + 0.03 * k), right=(0.40, 0.22, 1.64 + 0.03 * k), off={"l": (-0.10, 0.26, 0.66, 20), "r": (0.10, 0.30, 0.72 + 0.03 * k, 8)})
    out = lambda k: body(T, **UPRIGHT, pelvis=(-10, 0, 0), chest=(4, 0, 0), head=(30, 0, 0), left=(-0.48, 0.06, 1.62), right=(0.46, 0.02, 1.70), off={"l": (-0.10, 0.22, 0.54, 40), "r": (0.05, 0.26, 0.11, 8)})
    return acted((0, coil(0), None), (9, coil(1), EVEN), (10, out(0), SNAP), (34, out(1), EVEN), (42, falling(T), DROP), (46, falling(T), EVEN))


# --- defending, grabbing, and getting back up

def still(*a, **k):
    """A pose that is only held."""
    return lambda T: [body(T, *a, **k)] * 2


COVERED = dict(chest=(24, 14, 0), head=(16, 0, 0), left=(-0.02, 0.38, 1.40), right=(0.05, 0.30, 1.30))
SHIELD = dict(COVERED, hips=(0, -0.05, -0.37), pelvis=(10, 14, 0), chest=(30, 14, 0), head=(18, 0, 0), left=(-0.02, 0.40, 1.24), right=(0.05, 0.32, 1.14))
DROPPING = dict(UPRIGHT, pelvis=(4, 6, 0), chest=(14, 8, 0), head=(28, 4, 0), left=(-0.46, 0.18, 1.56), right=(0.47, 0.12, 1.50), off={"l": (-0.13, 0.08, 0.20, 52), "r": (0.15, -0.10, 0.32, 58)})
HANGING = dict(hips=(0, -0.02, -0.30), pelvis=(-3, 0, 0), chest=(0, 0, 0), head=(-18, 0, 0), left=(-0.24, 0.33, 1.80), right=(0.24, 0.33, 1.80), off={"l": (-0.10, 0.00, -0.21, 60), "r": (0.12, 0.10, -0.04, 52)})
ON_BACK = dict(hips=(0, 0.02, -0.89), pelvis=(-88, 4, 0), chest=(-86, 8, 0), head=(-78, 24, 0), left=(-0.56, -0.30, 0.12), right=(0.50, -0.02, 0.12), off={"l": (-0.17, 0.90, 0.12, -24), "r": (0.17, 0.56, 0.10, 4)})
ON_FACE = dict(hips=(0, 0, -0.87), pelvis=(88, 0, 0), chest=(86, 4, 0), head=(84, 40, 0), left=(-0.48, 0.52, 0.12), right=(0.44, 0.10, 0.12), off={"l": (-0.17, -0.90, 0.13, 70), "r": (0.18, -0.84, 0.13, 70)})


def lower(T):
    return acted((0, body(T, **SHIELD), None), (11, body(T), DROP))


def parry(T):
    return still(hips=(0, 0.10, -0.22), pelvis=(6, 34, 0), chest=(12, 60, 0), head=(7, 6, 0), left=(-0.06, 0.88, 1.48), right=(0.26, 0.10, 1.12), palms=True, front=(-0.16, 0.42, -10, 0), back=(0.20, -0.44, 40, 30))(T)


def spot_dodge(T):
    """Side on, out of the way by the width of him."""
    out = lambda k: body(T, hips=(0.03, -0.17, -0.20), pelvis=(-8, 74, 4), chest=(-10 + 2 * k, 92, 8), head=(6, 14, 4), left=(-0.02, 0.32, 1.30), right=(0.16, 0.02, 1.16), front=(-0.12, 0.24, 26, 6), back=(0.18, -0.36, 72, 0))
    return acted((0, body(T), None), (2, out(0), DROP), (15, out(1), EVEN), (24, body(T), DROP))


def air_dodge(T):
    out = lambda k: body(T, **UPRIGHT, pelvis=(-10, 62, 6), chest=(6, 84, 8), head=(10, 14, 4), left=(-0.04, 0.34, 1.26), right=(0.14, 0.08, 1.12), off={"l": (-0.10, 0.24, 0.50, 32), "r": (0.13, 0.00, 0.36, 52)})
    return acted((0, out(0), None), (28, out(1), EVEN), (42, body(T, **DROPPING), EASE), (50, body(T, **DROPPING), EVEN))


def grab(air):
    """Everything he has reaches: both arms, and the back leg behind them."""
    def made(T):
        g = falling(T) if air else body(T)
        coil = body(T, pelvis=(6, 10, 0), chest=(16, 14, 0), head=(6, 0, 0), left=(-0.26, 0.24, 1.16), right=(0.28, 0.16, 1.12), palms=True, **legs(air, dict(hips=(0, -0.04, -0.24)), {"l": (-0.12, 0.24, 0.42, 34), "r": (0.14, -0.06, 0.38, 54)}))
        out = lambda k: body(T, pelvis=(15, 0, 0), chest=(27, 0, 0), head=(4, 0, 0), left=(-0.19, 0.84 - 0.02 * k, 1.26), right=(0.19, 0.84 - 0.02 * k, 1.22),
                             **legs(air, dict(hips=(0, 0.13, -0.22), front=(-0.16, 0.42, -10, 0), back=(0.20, -0.52, 24, 44)), {"l": (-0.12, -0.30, 0.34, 58), "r": (0.14, -0.48, 0.44, 62)}))
        return acted((0, coil, None), (4, coil, EVEN), (5, out(0), SNAP), (15, out(1), EVEN), (20, body(T, hips=(0, 0.04, -0.25), pelvis=(8, 12, 0), chest=(21, 18, 0), left=(-0.17, 0.44, 1.14), right=(0.20, 0.36, 1.10), back=(0.20, -0.38, 32, 28)) if not air else g, DROP), (32, g, DROP))
    return made


def holding(air):
    return lambda T: still(pelvis=(5, 8, 0), chest=(12, 10, 0), head=(6, 0, 0), left=(-0.18, 0.64, 1.36), right=(0.18, 0.62, 1.32), **legs(air, dict(hips=(0, -0.03, -0.17), front=(-0.17, 0.32, -12, 0), back=(0.21, -0.34, 36, 10)), {"l": (-0.13, 0.12, 0.24, 48), "r": (0.15, -0.16, 0.34, 56)}))(T)


def knee(T):
    """Pulls whoever he holds onto his knee."""
    g = holding(False)(T)[0]
    coil = body(T, hips=(0, -0.10, -0.20), pelvis=(10, 20, 0), chest=(16, 14, 0), head=(6, 0, 0), left=(-0.18, 0.66, 1.38), right=(0.18, 0.64, 1.34), front=(-0.17, 0.26, -12, 0), back=(0.21, -0.38, 36, 40))
    hit = lambda k: body(T, hips=(0, 0.14, -0.08), pelvis=(-12, -14, 0), chest=(14 + 2 * k, 0, 0), head=(10, 0, 0), left=(-0.18, 0.50, 1.26), right=(0.18, 0.48, 1.22), front=(-0.16, 0.20, -14, 20), kick=(0.07, 0.24 - 0.02 * k, 0.56), toes=40)
    return acted((0, g, None), (1, coil, SNAP), (3, coil, EVEN), (4, hit(0), SNAP), (7, hit(1), EVEN), (14, g, DROP))


def thrown(way, air):
    """Pulls whoever it is in, turning away, and lets go with the whole body."""
    def made(T):
        g = falling(T) if air else body(T)
        coil = lambda k: body(T, pelvis=(2, 38, 0), chest=(4, 60 + 5 * k, 0), head=(8, 6, 0), left=(0.02, 0.46, 1.26), right=(0.28, 0.24, 1.22), **legs(air, dict(hips=(0.01, -0.12, -0.26 - 0.02 * k), back=(0.20, -0.36, 52, 4)), {"l": (-0.12, 0.26, 0.44, 30), "r": (0.14, -0.08, 0.38, 54)}))
        out = {
            "out": lambda k: body(T, pelvis=(12, -14, 0), chest=(22, -26, 0), head=(6, 0, 0), left=(-0.17, 0.88 - 0.02 * k, 1.30), right=(0.15, 0.94 - 0.02 * k, 1.28), palms=True, **legs(air, dict(hips=(0, 0.15, -0.23), front=(-0.16, 0.44, -10, 0), back=(0.20, -0.50, 22, 46)), {"l": (-0.12, 0.10, 0.28, 46), "r": (0.14, -0.46, 0.38, 62)})),
            "up": lambda k: body(T, pelvis=(-3, -4, 0), chest=(-12, -8, 0), head=(-30, 0, 0), left=(-0.17, 0.22, 2.06 - 0.03 * k), right=(0.17, 0.22, 2.08 - 0.03 * k), palms=True, **legs(air, dict(hips=(0, 0.04, -0.03), front=(-0.14, 0.18, -10, 34), back=(0.18, -0.24, 22, 50)), {"l": (-0.10, -0.06, 0.10, 68), "r": (0.13, 0.16, 0.32, 52)})),
            "down": lambda k: body(T, pelvis=(26, 0, 0), chest=(50, 0, 0), head=(20, 0, 0), left=(-0.16, 0.56, 0.42 + 0.03 * k), right=(0.16, 0.58, 0.40 + 0.03 * k), palms=True, **legs(air, dict(hips=(0, -0.08, -0.36), front=(-0.20, 0.24, -14, 0), back=(0.22, -0.40, 34, 30)), {"l": (-0.13, -0.24, 0.50, 58), "r": (0.15, -0.34, 0.60, 62)})),
        }[way]
        low = g if air else body(T, hips=(0, 0, -0.26), pelvis=(8, 12, 0), chest=(22, 16, 0), left=(-0.17, 0.42, 1.14), right=(0.20, 0.34, 1.10), back=(0.20, -0.36, 34, 26))
        return acted((0, holding(air)(T)[0], None), (4, coil(0), DROP), (9, coil(1), EVEN), (10, out(0), SNAP), (18, out(1), EVEN), (24, low, DROP), (36, g, DROP))
    return made


def get_up(T):
    """Up over one knee."""
    return acted((0, body(T, **ON_BACK), None),
                 (8, body(T, hips=(0, -0.12, -0.72), pelvis=(-30, 6, 0), chest=(8, 14, 0), head=(18, 6, 0), left=(-0.34, 0.30, 0.66), right=(0.42, -0.24, 0.30), off={"l": (-0.17, 0.42, 0.09, 0), "r": (0.18, 0.34, 0.09, 4)}), EASE),
                 (17, body(T, hips=(0, -0.04, -0.48), pelvis=(18, 22, 0), chest=(42, 30, 0), head=(12, 6, 0), left=(-0.18, 0.46, 0.90), right=(0.30, 0.24, 0.66), front=(-0.18, 0.26, -14, 0), back=(0.21, -0.26, 38, 44)), EASE),
                 (30, body(T), EASE))


# How thick he is round some of his joints.
FLESH = {"pelvis": .13, "spine_02": .13, "spine_03": .14, "calf_l": .065, "calf_r": .065, "lowerarm_l": .05, "lowerarm_r": .05, "hand_l": .05, "hand_r": .05}


def lowest(T, s):
    """How high the lowest part of him is."""
    at, turn = R.joints(T.me, s)
    points = [at[b].z - r for b, r in FLESH.items()]
    points.append((at["head"] + turn["head"] @ Vector((0, .02, .12))).z - .125)
    # Near the floor the fight lays a foot flat on it.
    return min(points + [at["foot_" + c].z - SOLE for c in "lr"])


def rolled(T, s, by):
    """Turned forward by so many degrees round his middle, with whatever is lowest on the floor."""
    at, turn = R.joints(T.me, s)
    q, home = tilt(by), T.me.at["pelvis"]
    parts = ("pelvis", "spine_03", "head", "calf_l", "calf_r")
    middle = sum((at[b] for b in parts), Vector()) / len(parts)
    s = s.copy()
    s.turn = {b: q @ x for b, x in turn.items()}
    round_ = lambda p: Vector((p.x, 0, 0)) + q @ (p - Vector((p.x, middle.y, middle.z)))
    s.hips = round_(home + s.hips) - home
    s.ankle = {c: round_(a) for c, a in s.ankle.items()}
    down = Vector((0, 0, lowest(T, s)))
    s.hips -= down
    s.ankle = {c: a - down for c, a in s.ankle.items()}
    return s


# Low on both feet and one hand, the other ready: out of every roll, and what a landing caught in time looks like.
CAUGHT = dict(hips=(0, -0.10, -0.47), pelvis=(34, 16, 0), chest=(62, 18, 0), head=(14, 4, 0), left=(-0.20, 0.52, 0.13), right=(0.26, 0.40, 0.66), front=(-0.22, 0.24, -16, 0), back=(0.24, -0.38, 40, 30))


def roll(way, last):
    """Over the shoulders and up again. The end is the same whichever way it went, as he may turn round for it."""
    def made(T):
        ball = body(T, **UPRIGHT, pelvis=(14, 0, 0), chest=(66, 0, 0), head=(92, 0, 0), left=(-0.19, 0.40, 0.72), right=(0.19, 0.40, 0.72), off={"l": (-0.10, 0.13, 0.60, 30), "r": (0.10, 0.10, 0.58, 34)})
        if way > 0:
            # In head first: both hands on the floor, and off the feet.
            first = body(T, hips=(0, 0.02, -0.38), pelvis=(38, 8, 0), chest=(64, 6, 0), head=(46, 0, 0), left=(-0.20, 0.62, 0.40), right=(0.22, 0.60, 0.36), front=(-0.14, 0.16, -8, 14), back=(0.18, -0.34, 24, 40))
            second = body(T, hips=(0, 0.22, -0.30), pelvis=(82, 0, 0), chest=(118, 0, 0), head=(138, 0, 0), left=(-0.20, 0.66, 0.10), right=(0.20, 0.66, 0.10), front=(-0.12, -0.26, 0, 50), back=(0.14, -0.40, 0, 56))
            a, b = 112, 318
        else:
            # Sits down into it, and onto his back.
            first = body(T, hips=(0, -0.14, -0.50), pelvis=(6, 8, 0), chest=(40, 6, 0), head=(44, 0, 0), left=(-0.22, 0.38, 0.72), right=(0.24, 0.36, 0.70), front=(-0.14, 0.24, -8, 0), back=(0.16, 0.10, 14, 10))
            second = rolled(T, body(T, **UPRIGHT, pelvis=(14, 0, 0), chest=(58, 0, 0), head=(78, 0, 0), left=(-0.21, 0.46, 0.74), right=(0.21, 0.46, 0.74), off={"l": (-0.11, 0.30, 0.34, 26), "r": (0.11, 0.27, 0.32, 30)}), -34)
            a, b = -72, -322
        out = lambda k: body(T, **dict(CAUGHT, hips=(0, -0.10, -0.47 + 0.02 * k)))
        turn = [rolled(T, ball, a + (b - a) * i / 9) for i in range(10)]
        return (acted((0, first, None), (3, second, EASE), (5, turn[0], EVEN)) + turn[1:-1] + acted((14, turn[-1], None), (17, out(0), DROP), (last - 9, out(1), EVEN), (last, body(T), DROP)))
    return made


def tech(T):
    """Slaps the floor with both hands, and pushes himself up off it."""
    slap = lambda k: body(T, hips=(0, -0.12, -0.50 + 0.02 * k), pelvis=(38, 8, 0), chest=(66, 6, 0), head=(16, 0, 0), left=(-0.27, 0.52, 0.11), right=(0.29, 0.50, 0.11), front=(-0.20, 0.20, -16, 0), back=(0.23, -0.30, 36, 30))
    return acted((0, slap(0), None), (8, slap(1), EVEN),
                 (14, body(T, hips=(0, -0.01, -0.26), pelvis=(12, 18, 0), chest=(28, 24, 0), left=(-0.24, 0.46, 0.92), right=(0.26, 0.34, 0.90), back=(0.21, -0.33, 38, 20)), EASE), (24, body(T), DROP))


# --- when nobody fights ------------------------------------------------------------------
#
# Slow, and never quite still: `clip.rs` takes several ticks for each of these frames.

HUNG = (-0.25, -1, 0)  # the little finger behind, as in an arm that hangs
SLOW = 72


def wave(k, times=1, late=0.0):
    return math.sin((k * times - late) * math.tau)


def bump(k, a, b, soft=0.06):
    """1 between two moments of the loop, 0 outside them."""
    return smooth((k - a) / soft) * (1 - smooth((k - b) / soft))


def ease(k, **more):
    """His weight on one leg, then more on the other, breathing, and a look aside."""
    over, breath, look = wave(k), wave(k, 2, 0.1), bump(k, 0.30, 0.46) - 0.7 * bump(k, 0.72, 0.84)
    up = 0.006 * breath
    a = dict(hips=(0.022 + 0.016 * over, 0.0, -0.004 - 0.004 * over), pelvis=(-1, 3, -2.0 - 1.2 * over), chest=(2 + 1.1 * breath, 4 + 1.0 * over, 1.6 + 0.8 * over),
             head=(4 - 1.5 * breath, 4 + 17 * look, 0.8), left=(-0.255 + 0.010 * over, 0.075, 0.905 + up), right=(0.265 + 0.010 * over, 0.055, 0.895 + up),
             front=(-0.125, 0.075, -14, 0), back=(0.115, -0.035, 10, 0), little=(HUNG, (-HUNG[0], *HUNG[1:])))
    a.update(more)
    return a


def slowly(at):
    return lambda T: [body(T, **at(i / SLOW)) for i in range(SLOW)]


def talk(k):
    """One hand says it with him: out and open, twice, and down again in between."""
    out, small = bump(k, 0.08, 0.36, 0.07), bump(k, 0.56, 0.74, 0.07)
    beat = 0.022 * wave(k, 6) * out
    g, up = out + 0.55 * small, 0.006 * wave(k, 2, 0.1)
    nod = 3.5 * bump(k, 0.10, 0.14, 0.05) + 3 * bump(k, 0.58, 0.62, 0.05)
    return ease(k, right=(0.235 + 0.035 * g, 0.205 + 0.135 * g, 1.035 + 0.135 * g + beat + up), little=(HUNG, (0.45 - 1.2 * g, -0.1, -1 + 0.75 * g)),
                chest=(3 + 1.5 * g, 3 - 5 * g, 1.2), head=(3 + nod, 2 + 6 * bump(k, 0.40, 0.52), -1.5 * g))


def ponder(k):
    """An arm across him, and the other hand at his chin."""
    up, tap = 0.006 * wave(k, 2, 0.1), 0.010 * bump(k, 0.42, 0.44, 0.03) + 0.010 * bump(k, 0.54, 0.56, 0.03)
    return ease(k, left=(0.115, 0.205, 1.075 + up), right=(0.055, 0.215 + tap, 1.455 + up), little=((-0.2, 0, -1), (0.55, -0.35, -0.75)),
                chest=(5 + wave(k, 2, 0.1), 5, 1.5), head=(13 - 3 * bump(k, 0.62, 0.86), 3 + 5 * bump(k, 0.62, 0.86), 3))


def kneel(k):
    """Down on one knee beside somebody, an arm on the other."""
    up = 0.005 * wave(k, 2, 0.1)
    return dict(hips=(0.0, -0.04, -0.455 + up * 0.4), pelvis=(8, 0, 0), chest=(24 + wave(k, 2, 0.1), 4, 0), head=(25, 2 + 6 * bump(k, 0.4, 0.6), 2),
                left=(-0.075, 0.47, 0.60), right=(0.17, 0.34 + 0.03 * bump(k, 0.15, 0.35), 0.56 + up), front=(-0.15, 0.36, -8, 0), back=(0.13, -0.44, 6, 66),
                little=((-0.7, 0, -0.7), (0.6, -0.2, -0.8)))


def listen(k):
    """Bent a little over whatever makes the sound, with his head to one side."""
    up = 0.006 * wave(k, 2, 0.1)
    return ease(k, hips=(0.018, -0.045, -0.030), pelvis=(6, 0, -1.5), chest=(13 + wave(k, 2, 0.1), 0, 2), head=(24 - 3 * bump(k, 0.45, 0.7), -6, 9 - 5 * bump(k, 0.45, 0.7)),
                left=(-0.245, 0.17, 0.90 + up), right=(0.255, 0.14, 0.89 + up))


def gaze(k):
    """Holds up both hands and turns them over: what is on them is new."""
    over, up = bump(k, 0.16, 0.44, 0.10) + bump(k, 0.70, 0.86, 0.10), 0.006 * wave(k, 2, 0.1)
    way = lambda side: (side * (0.9 - 1.7 * over), 0.1, -0.45)
    return ease(k, chest=(7 + wave(k, 2, 0.1), 0, 1), head=(25, -5 + 11 * bump(k, 0.30, 0.62, 0.12), 2),
                left=(-0.135, 0.345, 1.165 + 0.025 * over + up), right=(0.145, 0.325 + 0.02 * over, 1.140 + 0.02 * over + up), little=(way(-1), way(1)))


def hover(k):
    """Hangs in the air by what comes out of his hands: they are low, open and out from him, one knee up."""
    up, side = wave(k), wave(k, 1, 0.25)
    return dict(hips=(0.008 * side, 0.0, 0.018 * up), pelvis=(3, 8, 1.5 * side), chest=(5 - 2.0 * up, 10, -1.5 * side), head=(6, 2, 0),
                left=(-0.44 - 0.012 * up, 0.17, 1.045 + 0.030 * up), right=(0.47 + 0.012 * up, 0.09, 1.015 + 0.030 * wave(k, 1, 0.06)), little=((-0.55, -0.75, 0.25), (0.55, -0.75, 0.25)),
                off={"l": (-0.105, 0.15 + 0.012 * side, 0.385 + 0.022 * wave(k, 1, 0.12), 34), "r": (0.125, -0.13 - 0.016 * side, 0.165 + 0.022 * wave(k, 1, 0.2), 58)})


def soar(k):
    """One long line from the head to the toes, arms along it, hands behind to push. The game lays him flat."""
    up, side = wave(k, 2), wave(k, 1)
    return dict(hips=(0.004 * side, 0.03, 0.010 * up), pelvis=(-4, 5 * side, 0), chest=(-7, 3 * side, 0), head=(-34, 0, 0),
                left=(-0.335 - 0.012 * up, 0.03, 0.935 + 0.012 * side), right=(0.335 + 0.012 * up, 0.03, 0.935 - 0.012 * side), little=((-0.8, -0.55, 0), (0.8, -0.55, 0)),
                off={"l": (-0.085, -0.17 + 0.022 * wave(k, 2, 0.1), 0.012, 58), "r": (0.095, -0.27 - 0.022 * wave(k, 2, 0.1), 0.055, 62)})


def dizzy(k):
    """Feet wide to stay up at all, and everything over them goes round. A hand to his head."""
    x, y = wave(k), wave(k, 1, 0.25)
    return dict(hips=(0.055 * x, -0.02 + 0.035 * y, -0.135 - 0.018 * wave(k, 2)), pelvis=(6 - 4 * y, 8, 5 * x), chest=(17 - 9 * wave(k, 1, 0.31), 12, 9 * wave(k, 1, 0.06)),
                head=(27 - 9 * wave(k, 1, 0.38), 5, 15 * wave(k, 1, 0.13)), left=(-0.37 + 0.06 * x, 0.12 + 0.04 * y, 0.90 + 0.02 * x), right=(0.125 + 0.10 * x, 0.235 - 0.03 * y, 1.475 - 0.03 * wave(k, 2)),
                front=(-0.235, 0.17, -20, 0), back=(0.245, -0.16, 32, 0), little=(HUNG, (0.7, 0.1, -0.7)))


def climb(T):
    """Hand over the edge, a knee after it, and up. The fight lifts him past his hands."""
    return acted((0, body(T, **HANGING), None),
                 (5, body(T, hips=(0, -0.06, -0.16), pelvis=(10, 0, 0), chest=(20, 0, 0), head=(-4, 0, 0), left=(-0.25, 0.36, 1.38), right=(0.25, 0.36, 1.36), off={"l": (-0.11, 0.10, 0.34, 40), "r": (0.13, 0.02, 0.10, 56)}), DROP),
                 (11, body(T, hips=(0, -0.02, -0.12), pelvis=(30, 0, 0), chest=(48, 0, 0), head=(10, 0, 0), left=(-0.27, 0.46, 0.62), right=(0.27, 0.46, 0.60), off={"l": (-0.13, 0.26, 0.62, 20), "r": (0.13, -0.34, 0.20, 62)}), EASE),
                 (18, body(T, hips=(0, -0.04, -0.44), pelvis=(18, 14, 0), chest=(40, 20, 0), head=(8, 4, 0), left=(-0.22, 0.46, 0.80), right=(0.26, 0.34, 0.70), front=(-0.18, 0.26, -14, 0), back=(0.21, -0.28, 34, 36)), EASE),
                 (30, body(T), DROP))


# Hit: bent the way the blow goes at once, held for most of it, and caught at the end.
STAND = dict(front=(-0.19, 0.24, -14, 0), back=(0.22, -0.46, 42, 22))


def hurt(T, first, second, last):
    return acted((0, first, None), (11, second, EVEN), (20, last, EASE))


def reeling(air, behind):
    legs = {"off": {"l": (-0.17, 0.42, 0.38, 30), "r": (0.19, 0.24, 0.24, 48)}} if air and not behind else {"off": {"l": (-0.16, -0.18, 0.24, 50), "r": (0.19, -0.42, 0.40, 60)}} if air else STAND
    down = 0 if air else 1

    def made(T):
        if behind:
            at = lambda k: body(T, hips=(0, 0.13 - 0.03 * k, -0.17 * down), pelvis=(16, 10, 2), chest=(-9 + 6 * k, 2, 4), head=(-24 + 8 * k, -6, 4), left=(-0.44, 0.10, 1.34 - 0.05 * k), right=(0.46, 0.04, 1.20 - 0.05 * k), **legs)
        else:
            at = lambda k: body(T, hips=(0, -0.15 + 0.03 * k, -0.19 * down), pelvis=(-10, 30, -3), chest=(-27 + 8 * k, 46, -8), head=(-22 + 10 * k, 62 - 20 * k, -8), left=(-0.36, 0.34, 1.36 - 0.05 * k), right=(0.48, 0.02, 1.10 - 0.04 * k), **legs)
        end = body(T, hips=(0, -0.04, -0.27), pelvis=(8, 24, 0), chest=(21, 34, 0), left=(-0.17, 0.42, 1.16), right=(0.21, 0.26, 1.10)) if down else falling(T)
        return hurt(T, at(0), at(1), end)
    return made


def folded(T):
    """Hit from below: round the blow, everything else hanging from it."""
    at = lambda k: body(T, **UPRIGHT, pelvis=(-12, 10, 3), chest=(36 - 6 * k, 14, 3), head=(50 - 10 * k, 8, 4), left=(-0.30, 0.40, 0.90), right=(0.34, 0.32, 0.84), off={"l": (-0.15, 0.30, 0.22, 44), "r": (0.18, 0.12, 0.14, 62)})
    return hurt(T, at(0), at(1), falling(T))


def tumble(T):
    """Launched on his back, arms and legs left behind. The fight turns him over and over after it."""
    at = lambda k: body(T, **UPRIGHT, pelvis=(-62, 8, 3), chest=(-80 + 6 * k, 14, 6), head=(-92 + 10 * k, 16, 6), left=(-0.44, -0.12 + 0.05 * k, 1.56), right=(0.46, -0.20 + 0.05 * k, 1.34), off={"l": (-0.17, 0.74, 1.04, 34), "r": (0.20, 0.70, 0.74, 48)})
    return [at(i / 20) for i in range(21)]


def tumble_over(T):
    """The same from behind, face first."""
    at = lambda k: body(T, **UPRIGHT, pelvis=(60, 4, 3), chest=(42 + 6 * k, 8, 6), head=(26 + 10 * k, 8, 6), left=(-0.46, 0.40, 1.20), right=(0.48, 0.34, 1.02), off={"l": (-0.16, -0.66, 1.00, 52), "r": (0.19, -0.68, 0.72, 60)})
    return [at(i / 20) for i in range(21)]


def run(T):
    """The mannequin's sprint, one stride. A foot on the floor goes back exactly as fast as he goes forward."""
    long, ground, front = 4.90, 0.19, 0.38
    time = bpy.data.actions["Sprint_Loop"].frame_range[1] / bpy.context.scene.render.fps
    out = []
    # Left foot down at 0. In the template it is on the floor for a little longer.
    for i in range(STRIDE):
        u = i / STRIDE
        s = T.take("one", "Sprint_Loop", [u * time])[0]
        half = T.take("one", "Sprint_Loop", [((u + 0.5) % 1.0) * time])[0]
        # Both halves the same, or he limps: the mean of one step and the other mirrored.
        s = s.mix(mirrored(half), 0.5)
        # Lower and further forward: he goes twice as fast as the mannequin does.
        s.hips.z -= 0.035
        s.hips.y = 0.0
        posture(twist(s, pelvis=(5, 0, 0), chest=(3, 0, 0), head=(-14, 0, 0)), "run")
        for c, v in (("l", u), ("r", (u + 0.5) % 1.0)):
            a = s.ankle[c]
            x = -0.065 if c == "l" else 0.065
            a.x = x + (a.x - x) * 0.35
            on = lambda v: front - long * v
            if v <= ground:
                k = v / ground
                heel = math.radians(-8 * (1 - smooth(k * 4)) + 52 * smooth((k - 0.35) / 0.65))
                a.y = on(v) + (0.138 * (1 - math.cos(heel)) if heel > 0 else 0)
                a.z = SOLE * math.cos(heel) + (0.138 * math.sin(heel) if heel > 0 else 0.06 * -math.sin(heel))
                s.turn["foot_" + c] = tilt(math.degrees(heel))
            else:
                # Leaves the floor and comes back to it at that speed too, and swings as in the template between.
                w = 0.13
                lift = smooth((v - ground) / w)
                fall = smooth((1 - v) / w)
                y0, y1 = on(v) + 0.053, front + long * (1 - v)
                heel = math.radians(52)
                z0 = SOLE * math.cos(heel) + 0.138 * math.sin(heel) + (v - ground) * 1.9
                a.y = y0 * (1 - lift) + a.y * lift
                a.z = max(z0 * (1 - lift) + a.z * lift, 0.09)
                y1 = min(y1, 0.62)
                a.y = y1 * (1 - fall) + a.y * fall
                a.z = (0.086 + (1 - v) * 0.9) * (1 - fall) + a.z * fall
                q = s.turn["foot_" + c]
                q = tilt(52).slerp(q, lift)
                s.turn["foot_" + c] = tilt(-8).slerp(q, fall)
        out.append(s)
    return out


def mirrored(s):
    flip = lambda q: Quaternion((q.w, q.x, -q.y, -q.z))
    other = lambda b: b[:-1] + {"l": "r", "r": "l"}[b[-1]] if b[-2:] in ("_l", "_r") else b
    turn = {b: flip(s.turn[other(b)]) for b in s.turn}
    m = lambda v: Vector((-v.x, v.y, v.z))
    return R.Sample(turn, m(s.hips), {c: m(s.ankle[{"l": "r", "r": "l"}[c]]) for c in "lr"})


MOVES = {"Idle": idle, "Run": run, "Jab1": jab, "Jab2": cross, "Jab3": palms, "ForwardTilt": tilt_kick, "ForwardSmash": smash,
         "Walk": walk, "Skid": skid, "DashAttack": dash_attack, "Crouch": crouch, "JumpSquat": jump_squat, "JumpAhead": jump_ahead, "JumpBack": jump_back,
         "JumpUp": jump_up, "FastFall": fast_fall, "Flip": flip, "Land": land, "HurtFront": reeling(False, False), "HurtBehind": reeling(False, True),
         "HurtFrontAir": reeling(True, False), "HurtBehindAir": reeling(True, True), "HurtUp": folded, "Tumble": tumble, "TumbleOver": tumble_over,
         "UpTilt": handstand, "DownTilt": low_kick, "UpSmash": uppercut, "DownSmash": sweep, "Nair": side_kick, "Fair": push, "Bair": back_kick, "Uair": over_back, "Dair": stomp,
         "Bolt": throw(False), "BoltAir": throw(True), "Discharge": discharge(False), "DischargeAir": discharge(True), "Rush": rush, "Rise": rise,
         "SkySpin": spin, "SkyLance": lance, "SkyArc": arc, "SkyDrop": drop,
         "Shield": still(**SHIELD), "ShieldStun": still(**dict(SHIELD, hips=(0, -0.13, -0.38), pelvis=(-2, 14, 0))), "Lower": lower, "Parry": parry, "SpotDodge": spot_dodge, "AirDodge": air_dodge,
         "Helpless": still(**DROPPING), "Grab": grab(False), "GrabAir": grab(True), "Holding": holding(False), "HoldingAir": holding(True), "Pummel": knee,
         "Held": still(**dict(UPRIGHT, pelvis=(-6, 0, 0), chest=(-16, 4, 3), head=(4, 10, 4), left=(-0.40, 0.20, 1.12), right=(0.42, 0.12, 1.06), off={"l": (-0.13, 0.06, 0.16, 58), "r": (0.15, -0.10, 0.28, 62)})),
         "ThrowOut": thrown("out", False), "ThrowUp": thrown("up", False), "ThrowDown": thrown("down", False), "ThrowOutAir": thrown("out", True), "ThrowUpAir": thrown("up", True), "ThrowDownAir": thrown("down", True),
         "Down": still(**ON_BACK), "Faint": still(**ON_FACE), "GetUp": get_up, "RollAhead": roll(1, 30), "RollBack": roll(-1, 30), "Tech": tech, "TechAhead": roll(1, 34), "TechBack": roll(-1, 34),
         "Stand": slowly(ease), "Talk": slowly(talk), "Ponder": slowly(ponder), "Kneel": slowly(kneel), "Listen": slowly(listen), "Gaze": slowly(gaze),
         "Hover": slowly(hover), "Soar": slowly(soar), "Dizzy": slowly(dizzy), "Ledge": still(**HANGING), "Climb": climb}
ROUND = {"Idle": IDLE, "Crouch": IDLE, "Run": STRIDE, "Walk": STRIDE,
         **dict.fromkeys(("Stand", "Talk", "Ponder", "Kneel", "Listen", "Gaze", "Hover", "Soar", "Dizzy"), SLOW)}


# --- files ------------------------------------------------------------------------------

class Templates:
    def __init__(self, me):
        self.me, self.rigs, self.made = me, {}, []
        for n in ("one", "two"):
            had = set(bpy.data.objects)
            bpy.ops.import_scene.gltf(filepath=os.path.join(PACK, n + ".glb"))
            new = [o for o in bpy.data.objects if o not in had]
            self.made += new
            self.rigs[n] = R.Rig(next(o for o in new if o.type == "ARMATURE"), R.ABOUT)

    def take(self, lib, clip, seconds):
        return R.take(self.rigs[lib], self.me, clip, seconds)


def rig():
    rigs = [o for o in bpy.context.scene.objects if o.type == "ARMATURE"]
    if len(rigs) != 1:
        raise ValueError(f"expected one armature in the scene, found {[o.name for o in rigs]}")
    return rigs[0]


def play(o, name):
    o.animation_data_create()
    o.animation_data.action = bpy.data.actions[name]
    o.animation_data.action_slot = bpy.data.actions[name].slots[0]


def make(names):
    if os.path.exists(BLEND):
        bpy.ops.wm.open_mainfile(filepath=BLEND)
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=os.path.join(HERE, "..", "assets", "models", "third.glb"))
        # Only his shape: the paint is in the model.
        colours = {"skin": (.8, .8, .8), "head": (.8, .8, .8), "sweater": (.16, .10, .42), "top": (.16, .10, .42), "pant": (.12, .22, .38), "trouser": (.12, .22, .38), "boot": (.10, .05, .03), "shoe": (.10, .05, .03)}
        for m in bpy.data.materials:
            print("MATERIAL", m.name)
            colour = next((c for n, c in colours.items() if n in m.name.lower()), (.05, .05, .06))
            m.node_tree.nodes.clear()
            b, o = m.node_tree.nodes.new("ShaderNodeBsdfPrincipled"), m.node_tree.nodes.new("ShaderNodeOutputMaterial")
            b.inputs["Base Color"].default_value = (*colour, 1)
            b.inputs["Roughness"].default_value = .8
            m.node_tree.links.new(b.outputs[0], o.inputs[0])
            m.diffuse_color = (*colour, 1)
        for i in list(bpy.data.images):
            bpy.data.images.remove(i)
        names = names or list(MOVES)
    o = rig()
    keep = {a.name for a in bpy.data.actions}
    T = Templates(R.Rig(o))
    scene = bpy.context.scene
    built = {n: MOVES[n](T) for n in names}
    for x in T.made:
        bpy.data.objects.remove(x)
    for a in list(bpy.data.actions):
        if a.name not in keep or a.name in names:
            bpy.data.actions.remove(a)
    scene.render.fps = 60
    for n, samples in built.items():
        o.animation_data_create()
        o.animation_data.action = a = bpy.data.actions.new(n)
        a.use_fake_user = True
        for f, s in enumerate(samples + samples[:1] if n in ROUND else samples):
            R.pose(T.me, s, f)
    play(o, names[0])
    scene.frame_start, scene.frame_end = 0, 32
    bpy.ops.outliner.orphans_purge(do_recursive=True)
    os.makedirs(os.path.dirname(BLEND), exist_ok=True)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=BLEND, compress=True)


# What the fight plays: see crates/fight/src/clip.rs.
PLAYED = ["pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "head"] + [
    f"{b}_{s}" for b in ("clavicle", "upperarm", "lowerarm", "hand", "thigh", "foot") for s in "lr"]
ABOVE = {"pelvis": None, "foot_l": None, "foot_r": None, "spine_01": "pelvis", "spine_02": "spine_01", "spine_03": "spine_02", "neck_01": "spine_03", "head": "neck_01"} | {
    f"{b}_{s}": p if p == "spine_03" or p == "pelvis" else f"{p}_{s}" for s in "lr" for b, p in
    (("clavicle", "spine_03"), ("upperarm", "clavicle"), ("lowerarm", "upperarm"), ("hand", "lowerarm"), ("thigh", "pelvis"))}


FRAME_SIZE = (4 * len(PLAYED) + 8 * 3 + 2) * 2


def preflight(o):
    missing = [b for b in (*PLAYED, "calf_l", "calf_r") if b not in o.pose.bones]
    if missing:
        raise ValueError(f"{o.name}: missing bones: {', '.join(missing)}")
    actions = bpy.data.actions
    missing = MOVES.keys() - actions.keys()
    if missing:
        raise ValueError(f"missing actions: {', '.join(sorted(missing))}")
    # Playing.id is one byte, with zero reserved for no clip.
    if len(actions) > 255:
        raise ValueError(f"{len(actions)} actions, the fight can play at most 255")
    clips = {}
    for a in sorted(actions, key=lambda a: a.name):
        n = a.name
        name = n.encode()
        if not 1 <= len(name) <= 255 or n in clips:
            raise ValueError(f"{n!r}: expected a unique name of 1–255 UTF-8 bytes")
        if len(a.slots) != 1 or a.slots[0].target_id_type != "OBJECT" or a.is_empty:
            raise ValueError(f"{n}: expected a keyed action with one object slot for {o.name}")
        start, end = a.frame_range
        if start != 0 or not end.is_integer():
            raise ValueError(f"{n}: frame range {start:g}..{end:g} must start at 0 and end on a whole frame")
        frames = int(end) + (n not in ROUND)
        if not 1 <= frames <= 65535:
            raise ValueError(f"{n}: {frames} frames, expected 1–65535 after omitting any loop endpoint")
        if n in ROUND and frames != ROUND[n]:
            raise ValueError(f"{n}: loop ends at frame {end:g}, expected {ROUND[n]} (repeat frame 0 there)")
        clips[n] = name, frames
    return clips


def bake(o, clips):
    data = bytearray(b"DLCLIPS1" + struct.pack("<H", len(clips)))
    starts = {}

    def word(x, scale):
        if not math.isfinite(x):
            raise ValueError(f"{n} frame {f}: non-finite sample {x}")
        return struct.pack("<h", max(-32767, min(32767, round(x * scale))))

    # Blender's axes to the fight's (right, up, backward).
    axes = Matrix(((1, 0, 0), (0, 0, 1), (0, -1, 0)))
    bones = o.pose.bones
    rest = {b: bones[b].bone.matrix_local.to_3x3().inverted() for b in PLAYED}
    inverse_axes = axes.transposed()
    for n, (name, frames) in clips.items():
        play(o, n)
        data += struct.pack("<B", len(name)) + name + struct.pack("<BH", n in ROUND, frames)
        starts[n] = len(data)
        for f in range(frames):
            bpy.context.scene.frame_set(f)
            turn = {}
            for b in PLAYED:
                m = bones[b].matrix
                if not all(math.isfinite(x) for row in m for x in row):
                    raise ValueError(f"{n} frame {f}, bone {b}: non-finite transform")
                turn[b] = axes @ (m.to_3x3() @ rest[b]) @ inverse_axes
                det = turn[b].determinant()
                if not math.isfinite(det) or det == 0:
                    raise ValueError(f"{n} frame {f}, bone {b}: invalid transform, check scale")
            turn[None] = Matrix.Identity(3)
            for b in PLAYED:
                q = (turn[ABOVE[b]].inverted() @ turn[b]).to_quaternion()
                if q.w < 0:
                    q.negate()
                for x in (q.x, q.y, q.z, q.w):
                    data += word(x, 32767)
            # The same as our own poses say it, for whatever is not a bone: see `Pose`.
            euler = lambda m: (lambda e: Vector((-e[1], -e[0], -e[2])))(yxz(m))
            chest = euler(turn["pelvis"].inverted() @ turn["spine_03"])
            chest.y /= 0.65
            pelvis = euler(turn["pelvis"]) - Vector((0, chest.y * 0.35, 0))
            head = euler(turn["spine_03"].inverted() @ turn["head"])
            at = lambda b: Vector((bones[b].head.x, bones[b].head.z, bones[b].head.y))
            home = bones["pelvis"].bone.head_local
            hips = at("pelvis") - Vector((home.x, home.z, home.y))
            toe = [math.asin(max(-1, min(1, -(turn["foot_" + s] @ Vector((0, 0, -1))).y))) for s in "lr"]
            back = [(turn["foot_" + s] @ Vector((0, 1, 0))).y < 0 for s in "lr"]
            toe = [math.pi - t if b and t > 0 else t for t, b in zip(toe, back)]
            feet = []
            for s, pitch in zip("lr", toe):
                # Where the ankle would be if the foot had not turned on its ball: the fight turns it again.
                a, m = at("foot_" + s), turn["foot_" + s]
                free = max(0, min(1, (a.y - 0.16) / 0.24))
                yaw = -math.atan2(m[0][2], m[2][2]) * (1 - free)
                b = BALL * math.cos(pitch) - SOLE * math.sin(pitch)
                feet.append(a + Vector((b * math.sin(yaw), 0, b * math.cos(yaw) - b)))
            for v in (pelvis, chest, head, hips, at("hand_l"), at("hand_r"), *feet):
                for x in v:
                    data += word(x, 8192)
            for x in toe:
                data += word(x, 8192)
        assert len(data) - starts[n] == FRAME_SIZE * frames, n
    return data, starts


def check(data, starts):
    def stale(reason):
        raise ValueError(f"third.clips: {reason}. Run blender -b --python art/moves.py -- export")

    try:
        with open(OUT, "rb") as baked:
            old = baked.read()
    except FileNotFoundError:
        stale("missing bake")
    if old == data:
        return
    offset = next((i for i, (a, b) in enumerate(zip(old, data)) if a != b), min(len(old), len(data)))
    if offset == len(data):
        stale("unexpected trailing data")
    if offset < 10:
        stale("header or action count changed")
    for n, start in reversed(starts.items()):
        if offset >= start:
            frame, part = divmod(offset - start, FRAME_SIZE)
            channel = PLAYED[part // 8] if part < len(PLAYED) * 8 else "pose"
            stale(f"{n} frame {frame} ({channel}) differs or is truncated")
        if offset >= start - len(n.encode()) - 4:
            stale(f"{n}: action name, loop or frame count differs")


def export(check_only):
    bpy.ops.wm.open_mainfile(filepath=BLEND)
    o = rig()
    clips = preflight(o)
    import timing
    timing.check_lengths(clips, timing.timings())
    data, starts = bake(o, clips)
    if check_only:
        check(data, starts)
    else:
        with tempfile.TemporaryDirectory(dir=os.path.dirname(OUT)) as folder:
            path = os.path.join(folder, "third.clips")
            with open(path, "wb") as f:
                f.write(data)
            os.replace(path, OUT)
    print("CLIPS", "checked" if check_only else "exported", len(clips), "moves", len(data), "bytes")


def yxz(m):
    """Angles about y, x and z, taken in that order."""
    x = math.asin(max(-1, min(1, -m[1][2])))
    return math.atan2(m[0][2], m[2][2]), x, math.atan2(m[1][0], m[1][1])


def look(folder, names):
    bpy.ops.wm.open_mainfile(filepath=BLEND)
    os.makedirs(folder, exist_ok=True)
    scene, o = bpy.context.scene, rig()
    scene.render.engine = "BLENDER_EEVEE"
    scene.eevee.taa_render_samples = 8
    w = scene.world = bpy.data.worlds.new("w")
    w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (.5, .55, .62, 1)
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.rotation_euler = 3, (.6, .5, .3)
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    for x in (sun, cam):
        bpy.context.collection.objects.link(x)
    bpy.ops.mesh.primitive_plane_add(size=30)
    scene.camera, cam.data.type, cam.data.ortho_scale = cam, "ORTHO", 2.6
    scene.render.resolution_x = scene.render.resolution_y = 250
    for n in names or [a.name for a in bpy.data.actions]:
        play(o, n)
        last = round(bpy.data.actions[n].frame_range[1])
        for view, at in (("side", (8, 0.1, 1.35)), ("front", (3.5, 7, 1.5))):
            cam.location = at
            cam.rotation_euler = (Vector((0, 0.1, 1.05)) - cam.location).to_track_quat("-Z", "Y").to_euler()
            for f in range(0, last + 1, 12 if n in ROUND and n not in ("Run", "Walk") else 4 if view == "front" or n == "Run" else 1 if last < 20 else 2):
                scene.frame_set(f)
                scene.render.filepath = os.path.join(folder, f"{n}_{view}_{f:02d}.png")
                bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if args and args[0] == "make":
        make(args[1:])
    elif args in (["check"], ["export"]):
        try:
            export(args[0] == "check")
        except (ValueError, RuntimeError, OSError) as error:
            raise SystemExit(f"{BLEND}: {error}") from None
    elif len(args) >= 2 and args[0] == "look":
        look(args[1], args[2:])
    else:
        raise SystemExit(__doc__)
