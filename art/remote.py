"""What the round synthetic is steered with: a flat box with two sticks, a lit screen and an aerial.

blender -b --python art/remote.py
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *

reset()
BODY = material("remote_body", "#2a2d33", 0.5, 0.0)
PALE = material("remote_pale", "#d9dbdc", 0.4, 0.0)
STEEL = material("remote_steel", "#b4b9be", 0.24, 1.0)
CORE = material("energy", "#4f9dff", 0.3, emit=5)
parts = []
P = parts.append
P(box("body", (.230, .120, .036), (0, 0, 0), BODY, .014))
P(box("face", (.200, .096, .008), (0, 0, .019), PALE, .003))
P(box("screen", (.070, .044, .004), (0, .014, .024), CORE, .0015))
for s in (-1, 1):
    P(rod("well", (s * .068, -.004, .020), (s * .068, -.004, .026), .022, BODY, bevel=.002, segs=28))
    P(rod("stick", (s * .068, -.004, .022), (s * .068, -.004, .046), .0055, STEEL, segs=14))
    P(rod("thumb", (s * .068, -.004, .044), (s * .068, -.004, .051), .012, BODY, bevel=.002, segs=24))
    P(rod("grip", (s * .112, -.050, -.004), (s * .112, .045, -.004), .021, BODY, bevel=.008, segs=20))
P(rod("aerial", (.070, .055, .010), (.082, .150, .085), .0035, STEEL, r2=.0025, segs=10))
P(ball("tip", (.082, .150, .085), .0085, CORE))
mesh = join(parts, "remote")
weather_bake(mesh, size=512, wear=.6, grime=.6, wear_width=.002)
export("remote", [mesh])
