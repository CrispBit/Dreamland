"""Ground, bark and leaf pictures that repeat without a seam, the plants that wear them, and the
weathering on old concrete and boards. Used by outside.py."""
import math
import random

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

from common import srgb


# --- pictures -----------------------------------------------------------------
def cloud(n, power, seed, low=1, stretch=(1, 1)):
    """Noise that wraps round, 0 to 1. A higher power is smoother."""
    r = np.random.default_rng(seed)
    f = np.fft.fft2(r.standard_normal((n, n)))
    k = np.hypot(np.fft.fftfreq(n)[:, None] * n * stretch[1], np.fft.fftfreq(n)[None] * n * stretch[0])
    k[k < low] = 1e9
    a = np.fft.ifft2(f / k ** power).real
    a = (a - a.mean()) / a.std()
    return np.clip(a * .22 + .5, 0, 1).astype(np.float32)


def strokes(h, tone, count, length, width, rise, seed, fan=2 * math.pi):
    """Lay blades and twigs on top of each other, wrapping at the edges."""
    n = h.shape[0]
    r = np.random.default_rng(seed)
    for _ in range(count):
        x, y, a = r.random() * n, r.random() * n, (r.random() - .5) * fan
        l, w = length * (.5 + r.random()), width * (.6 + .8 * r.random())
        bend = (r.random() - .5) * 1.4
        t = np.linspace(0, 1, int(l * 1.5))[:, None]
        s = np.linspace(-1, 1, int(w * 3) + 2)[None]
        ang = a + bend * t
        cx, cy = x + l * t * np.cos(ang), y + l * t * np.sin(ang)
        half = w * np.sin(np.pi * np.minimum(t * .92 + .08, 1)) ** .6
        px = (cx - np.sin(ang) * s * half).astype(int) % n
        py = (cy + np.cos(ang) * s * half).astype(int) % n
        top = h[py[len(t) // 2, 0], px[len(t) // 2, 0]] * .5 + rise * (.5 + r.random())
        h[py, px] = top - rise * .5 * s ** 2
        tone[py, px] = r.random()


def relief(h, metres, pixels_wide):
    """A normal map from heights in metres."""
    d = metres / pixels_wide
    x = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) / (2 * d)
    y = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) / (2 * d)
    v = np.stack([-x, -y, np.ones_like(h)], -1)
    return v / np.linalg.norm(v, axis=-1, keepdims=True) * .5 + .5


def ramp(t, *colors):
    """Colours along 0 to 1, as they look on screen."""
    c = np.array([[int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)] for h in colors])
    p = np.linspace(0, 1, len(c))
    return np.stack([np.interp(t, p, c[:, i]) for i in range(3)], -1)


def picture(name, a, data=False):
    h, w = a.shape[:2]
    img = bpy.data.images.new(name, w, h)
    if data:
        img.colorspace_settings.name = "Non-Color"
    out = np.ones((h, w, 4), np.float32)
    out[..., :3] = np.clip(a, 0, 1)
    img.pixels.foreach_set(out.ravel())
    img.file_format = "JPEG"
    img.pack()
    return img


def painted(name, color, normal, rough=.9, two_sided=False):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.use_fake_user = True
    m.use_backface_culling = not two_sided
    nt = m.node_tree
    b = nt.nodes["Principled BSDF"]
    b.inputs["Roughness"].default_value = rough
    c, n = nt.nodes.new("ShaderNodeTexImage"), nt.nodes.new("ShaderNodeTexImage")
    c.image, n.image = picture(name + "_color", color), picture(name + "_normal", normal, True)
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nt.links.new(c.outputs[0], b.inputs["Base Color"])
    nt.links.new(n.outputs[0], nm.inputs["Color"])
    nt.links.new(nm.outputs[0], b.inputs["Normal"])
    return m


TILE = 3.2      # metres of ground in one picture


def ground_material():
    n = 2048
    big, mid, fine = cloud(n, 1.5, 1, 2), cloud(n, 1.1, 2, 12), cloud(n, .7, 3, 60)
    h = big * .022 + mid * .010 + fine * .005
    tone = mid * .5 + fine * .5
    soil = ramp(tone * .7 + big * .3, "#3a2f22", "#5b4a35", "#76634a")
    r = np.random.default_rng(5)
    yy, xx = np.mgrid[-24:25, -24:25]
    for _ in range(900):        # pebbles
        x, y, a, s = r.integers(n), r.integers(n), r.random() * 3.14, 3 + r.random() ** 3 * 17
        u, v = xx * math.cos(a) + yy * math.sin(a), (yy * math.cos(a) - xx * math.sin(a)) * 1.35
        d = 1 - (u * u + v * v) / (s * s)
        inside = d > 0
        px, py = (x + xx[inside]) % n, (y + yy[inside]) % n
        h[py, px] = np.maximum(h[py, px], h[y, x] + np.sqrt(d[inside]) * s * .0009)
        g = .30 + .18 * r.random()
        soil[py, px] = np.array([g * 1.03, g, g * .92]) * (.86 + .14 * d[inside, None])
    grass, which = np.zeros((n, n), np.float32), np.full((n, n), -1, np.float32)
    strokes(grass, which, 15000, 64, 2.6, .006, 6)
    thick = np.clip((big - .36) * 7, 0, 1)         # soil shows through in patches
    cover = (which >= 0) & (np.random.default_rng(9).random((n, n)) * .15 + thick > .5)
    blades = ramp(which, "#2f4220", "#43592a", "#566a33", "#6f7440")
    color = np.where(cover[..., None], blades, soil)
    h = h + np.where(cover, grass + .004, 0)
    shade = np.clip(1 + (h - cloud_blur(h)) * 34, .6, 1.2)
    return painted("ground_tile", color * shade[..., None], relief(h, TILE, n), .95)


def cloud_blur(h, k=14):
    n = h.shape[0]
    f = np.fft.fftfreq(n) * n
    g = np.exp(-(f[:, None] ** 2 + f[None] ** 2) / (2 * (n / (2 * math.pi * k)) ** 2))
    return np.fft.ifft2(np.fft.fft2(h) * g).real


def bark_material():
    """Old palm trunk: uneven rings where leaves have dropped, split along its length."""
    n = 1024
    a, b, c = cloud(n, 1.5, 11, 2), cloud(n, 1.7, 12, 3, (.5, 2)), cloud(n, 1.9, 13, 10, (.16, 1))
    y = np.linspace(0, 8, n, endpoint=False)[:, None] + (a - .5) * .9
    ring = y % 1       # one to every leaf that dropped
    lip = np.where(ring < .12, ring / .12, 1 - (ring - .12) * .75)
    h = lip * .020 + (c - .5) * .010 + (b - .5) * .004
    color = ramp(np.clip(lip * .75 + (c - .5) * .5 + (b - .5) * .3, 0, 1), "#2a211a", "#5d4e3e", "#85765f")
    return painted("bark_tile", color * (.82 + .36 * a)[..., None], relief(h, 1.1, n), .95)


def leaf_material():
    """One leaf: u across it, v from stem to tip. The left half is a darker kind than the right."""
    w, hh = 1024, 1024
    v, u = np.mgrid[0:hh, 0:w] / np.array([hh, w])[:, None, None]
    kind = u >= .5
    x = np.abs((u * 2 % 1) * 2 - 1)         # 0 at the midrib, 1 at the edge
    slant = (v * 15 - x * 2.6) % 1
    vein = np.exp(-((slant - .5) / .055) ** 2) * (1 - x * .75)
    fine = np.exp(-(((v * 120 - x * 14) % 1 - .5) / .2) ** 2)
    rib = np.exp(-(x / .045) ** 2)
    puff = np.sin(np.pi * slant) ** .7
    a = cloud(w, 1.3, 21, 3)
    t = np.clip(.30 + a * .42 + puff * .10 - x * .08, 0, 1)
    dark = ramp(t, "#1f3d1d", "#336029", "#4f7f36")
    light = ramp(t, "#3b5a23", "#5f8535", "#8ca64c")
    c = np.where(kind[..., None], light, dark)
    c = c + (vein * .11 + rib * .22 + fine * .012)[..., None] * np.array([1, 1, .55])
    old = np.clip((x - .86) * 7, 0, 1) * np.clip((a - .5) * 5, 0, 1)     # dry at the edges
    c = c * (1 - old[..., None]) + np.array([.52, .43, .22]) * old[..., None]
    h = puff * .004 * (1 - x * .5) - vein * .0015 + rib * .004
    return painted("leaf_tile", c, relief(h, .5, w), .48, two_sided=True)


WOOD_ROWS = {"siding": (0, 1, 2), "pine": (3, 4, 5), "paint": (6,), "end": (7,)}
WOOD_SIZE = 2.0     # metres of wood in the picture, both ways. Each row is an eighth of it.


def wood_material():
    """A sheet of boards to cut from, grain along u: weathered siding, crate pine, old paint, end grain."""
    n, rows = 2048, 8
    k = n // rows
    r = np.random.default_rng(71)
    warp, fibre, split = cloud(n, 2.3, 72, 1, (2.2, .45)), cloud(n, 1.45, 73, 3, (1, .012)), cloud(n, 1.75, 74, 2, (1, .022))
    blot, flake = cloud(n, 1.4, 75, 3), cloud(n, 1.35, 76, 6, (1, .4))
    color, h = np.zeros((n, n, 3)), np.zeros((n, n))
    x = np.arange(n)[None] / n
    for row in range(rows):
        s = slice(row * k, (row + 1) * k)
        y = np.arange(k)[:, None] / k
        w, f, c, b, fl = warp[s], fibre[s], split[s], blot[s], flake[s]
        bend, dark = np.zeros((k, n)), np.zeros((k, n))
        for _ in range({0: 1, 1: 0, 2: 1, 3: 1, 4: 1, 5: 2, 6: 0, 7: 0}[row]):     # knots
            kx, ky, a = r.random(), .12 + .76 * r.random(), .008 + .012 * r.random()
            dx = np.abs(x - kx)
            dx = np.minimum(dx, 1 - dx)
            dy = y - ky
            bend += np.sign(dy) * .16 * np.exp(-(dx / (a * 3.2)) ** 2 - (dy / .20) ** 2)
            dark = np.maximum(dark, np.clip(1.5 - np.hypot(dx / a, dy / (a * 6)), 0, 1))
        rings = .5 + .5 * np.sin(2 * np.pi * ((y - bend) * 11 + w * 9 + row * .37))
        grain = np.clip(.5 + (rings ** 1.6 - .4) * .22 + (f - .5) * .55, 0, 1)
        crack = np.clip((.115 - c) * 18, 0, 1) * .8
        if row < 3:
            grain, crack, dark = .5 + (grain - .5) * .55, crack * .55, dark * .6
            t = ramp(grain, "#483f36", "#6d604f", "#877967")
            grey = np.clip((b - .30) * 2.6, .15, .88)[..., None]
            t = t * (1 - grey) + ramp(grain, "#55524c", "#7f7b72", "#a09b90") * grey
            hh = grain * .0022 - crack * .004
        elif row < 6:
            t = ramp(grain, "#4a3e31", "#73634d", "#8d7d65")
            grey = np.clip((b - .36) * 2.4, .12, .8)[..., None]
            t = t * (1 - grey) + ramp(grain, "#534b40", "#857a69", "#a1978a") * grey
            hh = grain * .0018 - crack * .003
        elif row == 6:
            bare = np.clip((fl + f * .25 - .74) * 22, 0, 1)
            t = ramp(np.clip(b * .8 + f * .3, 0, 1), "#a59d8b", "#c3bcab", "#d2ccbd")
            t = t * (1 - bare[..., None]) + ramp(grain, "#594d40", "#857764") * bare[..., None]
            hh = (1 - bare) * .0016 + grain * bare * .001 + f * .0004
            crack = crack * .5
        else:
            age = np.hypot((x * 8 % 1) - .5, y - .5) * 34 + w * 6
            t = ramp(.5 + .5 * np.sin(age * 2 * np.pi / 2.2) * .6 + (f - .5) * .3, "#40311f", "#6b5438", "#84694a")
            hh = np.sin(age) * .0008
        t = t * (1 - crack * .72)[..., None] * (1 - dark * .5)[..., None]
        color[s], h[s] = t, hh - dark * .001
    return painted("wood_sheet", color, relief(h, WOOD_SIZE, n), .82)


class Timber:
    """Boards cut from the wood sheet, all in one mesh."""

    def __init__(self, rnd, shade=lambda p: (1, 1, 1)):
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.col = self.bm.verts.layers.float_color.new("tint")
        self.rnd, self.shade = rnd, shade

    def board(self, size, loc, kind="pine", rot=None, bevel=.005, tone=None):
        """`size` is along x, y and z. The grain follows the longest side."""
        order = sorted(range(3), key=lambda i: -size[i])        # long, wide, thin
        rnd, M = self.rnd, (rot.to_3x3() if rot else Matrix.Identity(3))
        off, row = rnd.random(), rnd.choice(WOOD_ROWS[kind])
        slack = max(.25 - size[order[1]], 0) / 2 * .8
        mid = (row + .5) * .25 + (rnd.random() * 2 - 1) * slack
        g = tone or (.74 + .36 * rnd.random() if kind == "siding" else .86 + .2 * rnd.random())
        # Each board of a wall is in the shade of the one above it.
        under = lambda v: .74 - .52 * v.co[order[1]] / size[order[1]] if kind == "siding" else 1
        warm = (1 + .05 * (rnd.random() - .5), 1, 1 - .08 * (rnd.random() - .3))
        part = bmesh.new()
        bmesh.ops.create_cube(part, size=1)
        for v in part.verts:
            v.co = Vector(c * s for c, s in zip(v.co, size))
        if bevel:
            bmesh.ops.bevel(part, geom=part.edges, offset=min(bevel, size[order[2]] * .3), segments=1, affect="EDGES")
        part.normal_update()
        made = {}
        for v in part.verts:
            p = M @ v.co + Vector(loc)
            n = self.bm.verts.new(p)
            n[self.col] = (*(g * under(v) * a * b for a, b in zip(warm, self.shade(p))), 1)
            made[v] = n
        for f in part.faces:
            face = self.bm.faces.new([made[v] for v in f.verts])
            axis = max(range(3), key=lambda i: abs(f.normal[i]))
            for l, v in zip(face.loops, f.verts):
                if axis == order[0]:
                    l[self.uv].uv = (off + v.co[order[1]] / WOOD_SIZE, 7.5 / 8 + v.co[order[2]] / WOOD_SIZE)
                else:
                    across = v.co[order[1]] if axis == order[2] else v.co[order[2]]
                    l[self.uv].uv = (off + v.co[order[0]] / WOOD_SIZE, (mid + across) / WOOD_SIZE)
        part.free()

    done = lambda self, name, mats: Plant.done(self, name, mats)


# --- plants -------------------------------------------------------------------
class Plant:
    """Collects leaves with their picture coordinates and a tint that darkens toward the root.

    The tint's alpha says how loose a point is: 1 less the metres it can be pushed. The game bends
    leaves by that, in `assets/shaders/sway.wesl`."""

    def __init__(self):
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.col = self.bm.verts.layers.float_color.new("tint")

    def vert(self, p, tint, loose=0.0):
        v = self.bm.verts.new(p)
        v[self.col] = (*(tint if hasattr(tint, "__len__") else (tint,) * 3), 1 - min(loose, .95))
        return v

    def face(self, vs, uvs, mat=0):
        f = self.bm.faces.new(vs)
        f.material_index, f.smooth = mat, True
        for l, t in zip(f.loops, uvs):
            l[self.uv].uv = t
        if mat == 0:
            f.normal_flip()  # Leaves face the sky or away from the wall; bark already faces out.

    def leaf(self, base, heading, tilt, length, width, droop, kind, tint, n=9, ripple=0.0, taper=.8):
        """A broad leaf, folded along the middle."""
        d = Vector((math.cos(heading), math.sin(heading), 0))
        side = Vector((-d.y, d.x, 0))
        prev = None
        for i in range(n + 1):
            t = i / n
            c = base + d * length * t * math.cos(tilt) + Vector((0, 0, length * (t * math.sin(tilt) - droop * t * t)))
            w = width * max(math.sin(math.pi * min(t * .95 + .05, 1)), 0) ** taper + .0004
            row = []
            for j in (-1, -.5, 0, .5, 1):
                lift = w * (abs(j) * .55 - j * j * .25) + ripple * w * math.sin(t * 17 + j * 2) * abs(j)
                row.append((self.vert(c + side * w * j + Vector((0, 0, lift)), tint * (.45 + .55 * min(t * 1.6, 1)), length * .30 * t ** 1.6),
                            (kind * .5 + .25 + j * .245, t)))
            if prev:
                for j in range(4):
                    q = (prev[j], prev[j + 1], row[j + 1], row[j])
                    self.face([a for a, _ in q], [b for _, b in q])
            prev = row

    def frond(self, base, heading, tilt, length, reach, droop, kind, tint, pairs, rnd, hang=.5, wide=.05):
        """A stem with narrow leaflets down both sides."""
        d = Vector((math.cos(heading), math.sin(heading), 0))
        side = Vector((-d.y, d.x, 0))
        at = lambda t: base + d * length * t * math.cos(tilt) + Vector((0, 0, length * (t * math.sin(tilt) - droop * t * t)))
        mid = kind * .5 + .25
        prev = None
        spine = []
        for i in range(9):
            t = i / 8
            w = length * .009 * (1.15 - t)
            c = at(t)
            row = [self.vert(c + side * w * a + Vector((0, 0, b * w)), tint * (.5 + .5 * t), length * .22 * t ** 1.8) for a, b in ((-1, 0), (0, 1), (1, 0))]
            spine.append(row[1].co)
            if prev:
                for j in range(2):
                    u = mid + (j - 1) * .01
                    self.face((prev[j], prev[j + 1], row[j + 1], row[j]),
                              ((u, t - .125), (u + .01, t - .125), (u + .01, t), (u, t)))
            prev = row
        for i in range(pairs):
            t = .14 + .86 * (i + .5) / pairs
            j = int(t * 8)
            c = spine[j].lerp(spine[j + 1], t * 8 - j)
            ahead = (at(min(t + .02, 1)) - at(t - .02)).normalized()
            long = reach * math.sin(math.pi * min(t * .80 + .17, 1)) ** .7
            for s in (-1, 1):
                l = long * (.85 + .3 * rnd.random())
                out = (side * s * (1 - .55 * t) + ahead * (.45 + .6 * t) + Vector((0, 0, .22 - .2 * rnd.random()))).normalized()
                flat = ahead * wide * reach
                shade = tint * (.62 + .38 * t) * (.88 + .24 * rnd.random())
                fall = lambda k: Vector((0, 0, -hang * l * k * k))
                give = length * .22 * t ** 1.8
                a = self.vert(c, shade * .8, give)
                m1 = self.vert(c + out * l * .42 + fall(.42) - flat, shade, give + l * .08)
                m2 = self.vert(c + out * l * .42 + fall(.42) + flat + Vector((0, 0, .35 * wide * reach)), shade, give + l * .08)
                e = self.vert(c + out * l + fall(1), shade * 1.05, give + l * .22)
                uv = ((mid, .05), (mid - .16, .5), (mid + .16, .5), (mid, .98))
                self.face((a, m1, m2) if s > 0 else (a, m2, m1), (uv[0], uv[1], uv[2]) if s > 0 else (uv[0], uv[2], uv[1]))
                self.face((m1, e, m2) if s > 0 else (m2, e, m1), (uv[1], uv[3], uv[2]) if s > 0 else (uv[2], uv[3], uv[1]))

    def blade(self, p, heading, height, width, lean, tint, kind):
        d = Vector((math.cos(heading), math.sin(heading), 0))
        side = Vector((-d.y, d.x, 0)) * width
        mid = p + d * lean * height * .35 + Vector((0, 0, height * .58))
        tip = p + d * lean * height + Vector((0, 0, height))
        u = kind * .5 + .33
        dark = [c * .42 for c in tint]
        a, b = self.vert(p - side, dark), self.vert(p + side, dark)
        c, e = self.vert(mid - side * .72, tint, height * .36), self.vert(mid + side * .72, tint, height * .36)
        f = self.vert(tip, [min(c_ * 1.15, 1) for c_ in tint], height)
        self.face((a, b, e, c), ((u, .1), (u + .05, .1), (u + .05, .5), (u, .5)))
        self.face((c, e, f), ((u, .5), (u + .05, .5), (u + .02, .9)))

    def trunk(self, points, r0, r1, rnd, mat=1):
        """A bent stem, wider at the foot, that wears the bark."""
        prev, run = None, 0
        steps, sides = 14, 12
        def at(t):
            k = t * (len(points) - 1)
            i = min(int(k), len(points) - 2)
            p = [points[max(i - 1, 0)], points[i], points[i + 1], points[min(i + 2, len(points) - 1)]]
            f = k - i
            return .5 * ((2 * p[1]) + (p[2] - p[0]) * f + (2 * p[0] - 5 * p[1] + 4 * p[2] - p[3]) * f * f
                         + (3 * p[1] - p[0] - 3 * p[2] + p[3]) * f ** 3)
        for i in range(steps + 1):
            t = i / steps
            c = at(t)
            if i:
                run += (c - at((i - 1) / steps)).length
            r = r1 + (r0 - r1) * (1 - t) + r0 * .55 * math.exp(-t * 16)
            row = []
            for j in range(sides):
                a = j / sides * 2 * math.pi
                row.append((self.vert(c + Vector((math.cos(a), math.sin(a), 0)) * r, .5 + .5 * min(t * 6, 1) * (1 - .4 * t ** 6)),
                            (j / sides * 2, run / 1.6)))
            row.append((row[0][0], (2, run / 1.6)))
            if prev:
                for j in range(sides):
                    q = (prev[j], prev[j + 1], row[j + 1], row[j])
                    self.face([a for a, _ in q], [b for _, b in q], mat)
            prev = row

    def done(self, name, mats):
        me = bpy.data.meshes.new(name)
        self.bm.to_mesh(me)
        self.bm.free()
        for m in mats:
            me.materials.append(m)
        me.color_attributes.active_color = me.color_attributes["tint"]
        me.color_attributes.render_color_index = me.color_attributes.find("tint")
        ob = bpy.data.objects.new(name, me)
        bpy.context.collection.objects.link(ob)
        return ob


def plants(rnd, leaf, bark):
    G = 2.39996
    out = {}
    def spin(i):
        return i * G + rnd.random() * .5

    p = Plant()
    for i in range(17):
        f = .6 + .55 * rnd.random()
        p.frond(Vector((0, 0, .02)), spin(i), .5 + .75 * rnd.random(), 1.05 * f, .27 * f, .5, i % 3 == 0, .75 + .3 * rnd.random(), 17, rnd, .25, .085)
    out["fern"] = p.done("fern", [leaf, bark])

    p = Plant()
    for i in range(11):
        f = .6 + .55 * rnd.random()
        p.leaf(Vector((0, 0, 0)), spin(i), .65 + .65 * rnd.random(), 1.6 * f, .24 * f, .6, i % 2, .75 + .3 * rnd.random(), 10, .10)
    out["broad"] = p.done("broad", [leaf, bark])

    for name, tall, r, n, long in (("tree", 6.5, .17, 26, 3.1), ("tall", 10.0, .20, 24, 3.4)):
        p = Plant()
        p.trunk([Vector(q) for q in ((0, 0, -.6), (r * 1.8, 0, tall * .35), (-r * 1.2, r * 1.5, tall * .7), (0, 0, tall))], r * 1.25, r * .72, rnd)
        for i in range(n):
            up = 1 - i / n          # young leaves stand, old ones hang
            p.frond(Vector((0, 0, tall - .12 + .15 * up)), spin(i), -.25 + 1.25 * up + .15 * rnd.random(), long * (.85 + .25 * rnd.random()),
                    .82, .28 + .30 * (1 - up), rnd.random() < .35, (.62 + .4 * up) * (.9 + .2 * rnd.random()), 30, rnd, .55, .045)
        out[name] = p.done(name, [leaf, bark])

    p = Plant()
    for i in range(46):
        a, d = rnd.random() * 6.28, abs(rnd.gauss(0, .2))
        g = .7 + .4 * rnd.random()
        p.blade(Vector((math.cos(a) * d, math.sin(a) * d, -.02)), a + rnd.gauss(0, .7), .24 + rnd.random() * .34, .008, .35 + rnd.random() * .5,
                (g, g, g * .8), i % 2)
    out["grass"] = p.done("grass", [leaf, bark])

    # A stem or two down a wall. It hangs from the origin, the wall is behind it at y = 0.
    for name, wide, long, strands in (("vine", 1.5, 3.4, 15), ("creeper", .6, 2.2, 6)):
        p = Plant()
        for i in range(strands):
            x, z, y = (rnd.random() - .5) * wide, .06, -.10
            l, drift = long * (.35 + .65 * rnd.random() ** .8), (rnd.random() - .5) * .4
            old = None
            while z > -l:
                y = min(y + .10, .035) if z > -.10 else .025 + .02 * rnd.random()
                w = .007 * (1.2 + z / l)
                loose = .05 * max(0, min(-z, 2))
                row = [p.vert(Vector((x + s * w, y, z)), .5, loose) for s in (-1, 1)]
                if old:
                    p.face((old[0], row[0], row[1], old[1]), ((.74, .3), (.74, .4), (.76, .4), (.76, .3)))
                old = row
                for _ in range(2):
                    s = (.055 + .05 * rnd.random()) * (1.15 + .5 * z / l)
                    a, tip = rnd.random() * 6.28, .5 + .5 * rnd.random()
                    side = Vector((math.cos(a), .35 * rnd.random(), math.sin(a) * .6 - .4)).normalized()
                    out_ = Vector((.25 * math.cos(a), .75 + .3 * rnd.random(), .3)).normalized()
                    over = side.cross(out_).normalized() * s * .5
                    c = Vector((x, y + .015 + .03 * rnd.random(), z))
                    g, k = (.62 + .5 * rnd.random()) * (.8 + .2 * tip), int(rnd.random() < .6)
                    q = [p.vert(Vector((x, y, z)), g * .6, loose)]
                    q.extend(p.vert(v, g * d, loose + .05 * d) for v, d in ((c + side * s * .55 - over, 1), (c + side * s * 1.25 - out_ * s * .25, 1.05), (c + side * s * .55 + over, 1),
                                                       (c + side * s * .55 + out_ * s * .10, .9)))
                    u = k * .5 + .25
                    uv = ((u, .05), (u - .2, .5), (u, .97), (u + .2, .5), (u, .5))
                    for tri in ((0, 1, 4), (1, 2, 4), (2, 3, 4), (3, 0, 4)):
                        p.face([q[j] for j in tri], [uv[j] for j in tri])
                z -= .085
                x += drift * .085 + rnd.gauss(0, .012)
        out[name] = p.done(name, [leaf, bark])

    # Dropped by the palms, dry and flat on the ground.
    p = Plant()
    p.frond(Vector((0, 0, .10)), 0, .12, 2.3, .42, .14, 1, Vector((1.0, .44, .55)), 26, rnd, .16, .05)
    out["fallen"] = p.done("fallen", [leaf, bark])
    return out


def turf(name, x0, x1, y0, y1, height_at, density, rnd, leaf, size=6.0):
    """Short grass in square patches, so what is out of sight costs nothing."""
    out = []
    nx, ny = max(1, round((x1 - x0) / size)), max(1, round((y1 - y0) / size))
    for i in range(nx):
        for j in range(ny):
            p = Plant()
            ax, ay = x0 + (x1 - x0) * i / nx, y0 + (y1 - y0) * j / ny
            w, h = (x1 - x0) / nx, (y1 - y0) / ny
            made = 0
            for _ in range(int(w * h * 9)):         # tufts
                x, y = ax + rnd.random() * w, ay + rnd.random() * h
                k = density(x, y)
                if rnd.random() > k:
                    continue
                for _ in range(5 + int(rnd.random() * 5)):
                    a, r = rnd.random() * 6.28, rnd.random() * .07
                    q = (x + math.cos(a) * r, y + math.sin(a) * r)
                    g, dry = .75 + .4 * rnd.random(), rnd.random() ** 3
                    p.blade(Vector((*q, height_at(*q) - .012)), a + rnd.gauss(0, .8), (.045 + .075 * rnd.random()) * (.6 + .6 * k), .0062,
                            .3 + .8 * rnd.random(), (g * (1 + .8 * dry), g, g * .75), 1)
                    made += 1
            if made:
                out.append(p.done(f"turf_{name}_{i}_{j}", [leaf]))
            else:
                p.bm.free()
    return out


# --- weathering ---------------------------------------------------------------
def _noise(h, scale, detail=5):
    n = h.N("ShaderNodeTexNoise")
    n.inputs["Scale"].default_value, n.inputs["Detail"].default_value = 1.0, detail
    v = h.N("ShaderNodeVectorMath")
    v.operation = "MULTIPLY"
    v.inputs[1].default_value = scale
    h.L(h.co, v.inputs[0])
    h.L(v.outputs[0], n.inputs["Vector"])
    return n.outputs[0]


def _wave(h, v, every, offset=0.0):
    """Distance to the nearest of a row of lines, in metres."""
    m = h.math("PINGPONG", h.math("ADD", v, offset), every / 2)
    return m


def _cracks(h, scale, wide, where):
    vor = h.N("ShaderNodeTexVoronoi")
    vor.feature = "DISTANCE_TO_EDGE"
    vor.inputs["Scale"].default_value = scale
    mixv = h.N("ShaderNodeVectorMath")
    mixv.operation = "ADD"
    off = h.N("ShaderNodeTexNoise")
    off.inputs["Scale"].default_value = 2.2
    h.L(h.co, off.inputs["Vector"])
    s = h.N("ShaderNodeVectorMath")
    s.operation = "SCALE"
    s.inputs["Scale"].default_value = .55
    h.L(off.outputs[1], s.inputs[0])
    h.L(h.co, mixv.inputs[0])
    h.L(s.outputs[0], mixv.inputs[1])
    h.L(mixv.outputs[0], vor.inputs["Vector"])
    line = h.math("SUBTRACT", 1.0, h.step(vor.outputs["Distance"], 0.0, wide * scale))
    return h.math("MULTIPLY", line, where)


def rgb(c):
    return (*srgb(c), 1)


def fracture(m, h):
    """What shows where the surface has come away: broken aggregate, and bars gone to rust."""
    name = m.name.split(".")[0]
    if name == "rebar":
        rust = _noise(h, (30, 30, 12), 6)
        return {"height": h.math("MULTIPLY", rust, .004),
                "color": lambda tone: h.mix(h.step(rust, .3, .7), rgb("#3a2118"), rgb("#8a4b27"))}
    v = h.N("ShaderNodeTexVoronoi")
    v.inputs["Scale"].default_value = 26
    h.L(h.co, v.inputs["Vector"])
    lump = h.math("SUBTRACT", 1.0, h.step(v.outputs["Distance"], .15, .62))
    rough = _noise(h, (14, 14, 14), 8)
    def color(tone):
        stone = h.mix(h.step(rough, .3, .7), rgb("#6d675c"), rgb("#a39b8b"))
        c = h.mix(lump, rgb("#857e70"), stone)
        c = h.mix(h.step(h.coarse, .5, .7), c, rgb("#5e5a48"))
        return c
    return {"height": h.math("ADD", h.math("MULTIPLY", lump, .008), h.math("MULTIPLY", rough, .014)), "color": color}


def upward(h):
    """1 where the surface faces the sky."""
    n = h.N("ShaderNodeNewGeometry")
    xyz = h.N("ShaderNodeSeparateXYZ")
    h.L(n.outputs["Normal"], xyz.inputs[0])
    return xyz.outputs[2]


def rock(m, h):
    """Grey stone with bands and lichen, moss wherever rain can sit."""
    if m.name.split(".")[0] != "rock":
        return rubble(m, h)
    rough, fine = _noise(h, (5, 5, 5), 9), _noise(h, (26, 26, 26), 6)
    band = _noise(h, (1.2, 1.2, 9), 7)
    crack = _cracks(h, 2.4, .010, h.step(h.coarse, .42, .55))
    moss = h.step(h.math("ADD", h.math("MULTIPLY", upward(h), .30), _noise(h, (3, 3, 3), 8)), .66, .78)
    height = h.math("ADD", h.math("MULTIPLY", rough, .030), h.math("ADD", h.math("MULTIPLY", fine, .008), h.math("MULTIPLY", crack, -.014)))
    height = h.math("ADD", height, h.math("MULTIPLY", h.math("MULTIPLY", moss, h.fine), .02))
    def color(tone):
        c = h.mix(h.step(rough, .28, .72), rgb("#4d4c48"), rgb("#8d8a80"))
        c = h.mix(h.math("MULTIPLY", h.step(band, .5, .62), .45), c, rgb("#a09a8a"))
        c = h.mix(h.math("MULTIPLY", h.step(fine, .62, .70), .5), c, rgb("#b3b19d"))
        c = h.mix(h.math("MULTIPLY", crack, .8), c, rgb("#24231f"))
        return h.mix(h.math("MULTIPLY", moss, .9), c, h.mix(h.step(h.fine, .35, .65), rgb("#333f1c"), rgb("#5f6b35")))
    return {"height": height, "color": color}


def rubble(m, h):
    """Fallen pieces of wall: the same concrete, mossy on top."""
    if m.name.split(".")[0] != "old_concrete":
        return fracture(m, h)
    e = concrete(-50, 50)(m, h)
    moss = h.step(h.math("ADD", h.math("MULTIPLY", upward(h), .20), _noise(h, (3.4, 3.4, 3.4), 8)), .64, .76)
    return {"height": h.math("ADD", e["height"], h.math("MULTIPLY", h.math("MULTIPLY", moss, h.fine), .015)),
            "color": lambda tone: h.mix(h.math("MULTIPLY", moss, .88), e["color"](tone), h.mix(h.step(h.fine, .35, .65), rgb("#39441f"), rgb("#66703a")))}


def flagstone(m, h):
    """Paving walked on for a very long time: pitted, cracked, lichen in the quiet corners."""
    name = m.name.split(".")[0]
    if name == "rock":
        return rock(m, h)
    if not name.startswith("flag"):
        return None
    rough, fine = _noise(h, (4, 4, 4), 9), _noise(h, (30, 30, 30), 5)
    pits = h.math("SUBTRACT", 1.0, h.step(_noise(h, (22, 22, 22), 3), .30, .38))
    crack = _cracks(h, .9, .008, h.step(h.coarse, .50, .60))
    lichen = h.math("MULTIPLY", h.step(_noise(h, (2.2, 2.2, 2.2), 9), .56, .66), h.step(fine, .40, .60))
    height = h.math("ADD", h.math("MULTIPLY", rough, .016), h.math("SUBTRACT", h.math("MULTIPLY", fine, .003),
                    h.math("MULTIPLY", h.math("MAXIMUM", h.math("MULTIPLY", pits, .5), crack), .009)))
    def color(tone):
        c = h.mix(h.math("MULTIPLY", h.step(rough, .60, .38), .5), tone, rgb("#3f4148"))
        c = h.mix(h.math("MULTIPLY", h.step(fine, .56, .70), .35), c, rgb("#8f9094"))
        c = h.mix(h.math("MULTIPLY", h.math("MAXIMUM", crack, h.math("MULTIPLY", pits, .5)), .8), c, rgb("#202226"))
        return h.mix(h.math("MULTIPLY", lichen, .55), c, rgb("#7f8566"))
    return {"height": height, "color": color}


def indoors(m, h):
    """Rooms nobody has looked after: paint that has run and lifted, floors with stains and fine cracks."""
    name = m.name.split(".")[0]
    x, y, z = h.co_xyz
    if name in ("wall_paint", "wall_lower"):
        orange = _noise(h, (70, 70, 70), 3)
        run = h.math("MULTIPLY", h.step(_noise(h, (9, 9, .45), 6), .54, .74), h.step(z, .2, 3.6))
        low = h.math("SUBTRACT", 1.0, h.step(z, .1, .8))
        patch = _noise(h, (3.1, 3.1, 3.1), 10)
        bare = h.step(h.math("ADD", patch, h.math("MULTIPLY", low, .09)), .685, .70)
        edge = h.math("SUBTRACT", h.step(patch, .665, .69), bare, True)
        height = h.math("ADD", h.math("MULTIPLY", orange, .0010), h.math("ADD", h.math("MULTIPLY", bare, -.0018), h.math("MULTIPLY", edge, .0010)))
        def color(tone):
            c = h.mix(h.math("MULTIPLY", h.step(h.coarse, .35, .7), .22), tone, rgb("#6d8196"))
            c = h.mix(h.math("MULTIPLY", run, .45), c, rgb("#222b35"))
            c = h.mix(h.math("MULTIPLY", low, h.math("MULTIPLY", h.step(h.mid, .35, .65), .55)), c, rgb("#20242a"))
            return h.mix(bare, c, h.mix(orange, rgb("#6a6c6c"), rgb("#92938f")))
        return {"height": height, "color": color}
    if name in ("concrete", "ceiling"):
        rough, fine = _noise(h, (6, 6, 6), 9), _noise(h, (45, 45, 45), 4)
        pits = h.math("SUBTRACT", 1.0, h.step(_noise(h, (34, 34, 34), 2), .28, .34))
        crack = _cracks(h, .7, .006, h.step(h.coarse, .50, .58))
        stain = h.step(_noise(h, (1.1, 1.1, 1.1), 7), .54, .66)
        ring = h.math("MULTIPLY", h.step(_noise(h, (1.1, 1.1, 1.1), 7), .51, .54), h.math("SUBTRACT", 1.0, stain))
        height = h.math("ADD", h.math("MULTIPLY", rough, .0030), h.math("SUBTRACT", h.math("MULTIPLY", fine, .0010),
                        h.math("MULTIPLY", h.math("MAXIMUM", pits, crack), .0030)))
        def color(tone):
            c = h.mix(h.math("MULTIPLY", h.step(rough, .3, .7), .4), tone, rgb("#85878a"))
            c = h.mix(h.math("MULTIPLY", stain, .45), c, rgb("#37383a"))
            c = h.mix(h.math("MULTIPLY", ring, .30), c, rgb("#2c2a28"))
            return h.mix(h.math("MULTIPLY", h.math("MAXIMUM", crack, h.math("MULTIPLY", pits, .6)), .8), c, rgb("#1d1e20"))
        return {"height": height, "color": color}
    return None


def concrete(foot, tops):
    """Cast concrete left alone for a very long time. `foot` is where the ground is."""
    def detail(m, h):
        if m.name.split(".")[0] in ("aggregate", "rebar"):
            return fracture(m, h)
        if m.name.split(".")[0] not in ("old_concrete", "wall_cap"):
            return boards(m, h)
        x, y, z = h.co_xyz
        along = h.math("ADD", x, y)
        pits = h.math("SUBTRACT", 1.0, h.step(_noise(h, (38, 38, 38), 2), .30, .37))
        rough = _noise(h, (9, 9, 9), 8)
        crack = _cracks(h, .55, .010, h.step(h.coarse, .47, .56))
        pour = h.math("SUBTRACT", 1.0, h.step(_wave(h, z, 1.45, .3), .004, .014))
        ax, az = _wave(h, along, 1.5, .1), _wave(h, z, 1.45, 1.02)
        d = h.math("SQRT", h.math("ADD", h.math("MULTIPLY", ax, ax), h.math("MULTIPLY", az, az)))
        tie = h.math("SUBTRACT", 1.0, h.step(d, .026, .036)) if m.name.startswith("old") else 0.0
        height = h.math("ADD", h.math("MULTIPLY", rough, .010), h.math("MULTIPLY", h.math("MAXIMUM", h.math("MULTIPLY", pits, .4),
                        h.math("MAXIMUM", crack, h.math("MAXIMUM", h.math("MULTIPLY", pour, .45), tie))), -.012))
        streak = h.step(_noise(h, (2.6, 2.6, .16), 6), .50, .72)
        fall = h.step(z, foot, tops)
        run = h.math("MULTIPLY", streak, h.math("ADD", .25, h.math("MULTIPLY", fall, .6)))
        low = h.math("SUBTRACT", 1.0, h.step(z, foot, foot + 2.2))
        patch = _noise(h, (1.3, 1.3, 1.0), 9)
        moss = h.step(h.math("ADD", h.math("MULTIPLY", low, .24), patch), .58, .70)
        height = h.math("ADD", height, h.math("MULTIPLY", h.math("MULTIPLY", moss, h.fine), .02))
        def color(tone):
            c = h.mix(h.step(rough, .3, .7), rgb("#7c7a72"), rgb("#9d998d"))
            c = h.mix(run, c, rgb("#4a4840"))
            c = h.mix(h.math("MULTIPLY", h.math("MAXIMUM", crack, h.math("MAXIMUM", tie, h.math("MULTIPLY", pour, .5))), .8), c, rgb("#2d2b27"))
            c = h.mix(h.math("MULTIPLY", pits, .35), c, rgb("#55524b"))
            return h.mix(h.math("MULTIPLY", moss, .85), c, h.mix(h.step(h.fine, .35, .65), rgb("#39441f"), rgb("#66703a")))
        return {"height": height, "color": color}
    return detail


def boards(m, h):
    """Wood: grain along the board, each board its own shade, the paint worn off the trim."""
    name = m.name.split(".")[0]
    if name not in ("siding", "crate", "house_trim"):
        return None
    x, y, z = h.co_xyz
    if name == "siding":
        grain, row = _noise(h, (1.3, 1.3, 46), 7), h.math("FLOOR", h.math("DIVIDE", h.math("SUBTRACT", z, .25), .2179))
    elif name == "crate":
        grain, row = _noise(h, (2.2, 2.2, 38), 7), h.math("FLOOR", h.math("DIVIDE", z, .21))
    else:
        grain, row = _noise(h, (9, 9, 9), 8), None
    crack = h.math("SUBTRACT", 1.0, h.step(grain, .26, .36))
    height = h.math("SUBTRACT", h.math("MULTIPLY", grain, .006), h.math("MULTIPLY", crack, .004))
    if name == "crate":
        gap = h.math("SUBTRACT", 1.0, h.step(_wave(h, z, .21, 0.0), .003, .008))
        height = h.math("SUBTRACT", height, h.math("MULTIPLY", gap, .01))
    def color(tone):
        if name == "house_trim":
            bare = h.step(h.mid, .60, .66)
            return h.mix(bare, h.mix(grain, rgb("#b5ad9a"), rgb("#d8d1c0")), rgb("#76685a"))
        w = h.N("ShaderNodeTexWhiteNoise")
        w.noise_dimensions = "1D"
        h.L(row, w.inputs["W"])
        a, b, c = ("#4b3f33", "#8a7760", "#a08d74") if name == "siding" else ("#54402a", "#8f7048", "#ab8b5e")
        t = h.mix(h.step(grain, .25, .75), rgb(a), h.mix(w.outputs[0], rgb(b), rgb(c)))
        t = h.mix(h.math("MULTIPLY", h.step(h.coarse, .45, .75), .45), t, rgb("#7d7a72"))      # silvered by weather
        return h.mix(h.math("MULTIPLY", crack, .7), t, rgb("#2a2119"))
    return {"height": height, "color": color}
