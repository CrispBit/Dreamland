//! Solids that are not boxes standing square: turned boxes, ramps, wedges, anything convex.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};

/// Steeper than this is a wall and not a floor. The upward part of its normal, about 50 degrees.
pub const WALKABLE: f32 = 0.64;

#[derive(Clone, Debug)]
pub struct Hull {
    /// Outward normals, and how far along them the surface is.
    planes: Vec<(Vec3, f32)>,
    pub lo: Vec3,
    pub hi: Vec3,
    /// Its shadow from straight above, going round once.
    outline: Vec<Vec2>,
}

impl Hull {
    /// From a mesh, if it is convex and has an inside.
    pub fn new(points: &[Vec3], triangles: &[[usize; 3]]) -> Result<Self, String> {
        let lo = points.iter().copied().reduce(Vec3::min).ok_or("it is empty")?;
        let hi = points.iter().copied().reduce(Vec3::max).ok_or("it is empty")?;
        if (hi - lo).min_element() < 0.01 {
            return Err("it is flat: a solid needs some thickness".into());
        }
        let middle = points.iter().sum::<Vec3>() / points.len() as f32;
        let mut planes: Vec<(Vec3, f32)> = vec![];
        for t in triangles {
            let [a, b, c] = t.map(|i| points[i]);
            let Some(n) = (b - a).cross(c - a).try_normalize() else { continue };
            let n = if n.dot(middle - a) > 0.0 { -n } else { n };
            let d = points.iter().map(|p| p.dot(n)).fold(f32::MIN, f32::max);
            if d - a.dot(n) > 0.02 {
                return Err("it is not convex: split it into convex pieces".into());
            }
            if !planes.iter().any(|(m, e)| m.dot(n) > 0.9995 && (e - d).abs() < 0.01) {
                planes.push((n, d));
            }
        }
        if planes.len() < 4 {
            return Err("it is not closed".into());
        }
        Ok(Self {
            planes,
            lo,
            hi,
            outline: around(points.iter().map(|p| p.xz()).collect()),
        })
    }

    /// Whether it is as good as a plain box standing square to the world. Rounded edges do not count.
    pub fn is_box(&self) -> bool {
        self.planes.iter().all(|(n, e)| {
            let corner = Vec3::select(n.cmpgt(Vec3::ZERO), self.hi, self.lo);
            corner.dot(*n) - e < 0.05
        })
    }

    pub fn shift(&mut self, by: Vec3) {
        self.planes.iter_mut().for_each(|(n, d)| *d += n.dot(by));
        self.outline.iter_mut().for_each(|p| *p += by.xz());
        self.lo += by;
        self.hi += by;
    }

    /// Where a line goes in and comes out, as shares of `d`, and whether it comes out through something
    /// flat enough to stand on. `margin` makes the hull that much thicker.
    fn through(&self, a: Vec3, d: Vec3, margin: f32) -> Option<(f32, f32, bool)> {
        let (mut t0, mut t1, mut flat) = (f32::MIN, f32::MAX, false);
        for (n, e) in &self.planes {
            let (gap, speed) = (e + margin - n.dot(a), n.dot(d));
            if speed.abs() < 1e-7 {
                if gap < 0.0 {
                    return None;
                }
            } else if speed > 0.0 {
                if gap / speed < t1 {
                    (t1, flat) = (gap / speed, n.y >= WALKABLE);
                }
            } else {
                t0 = t0.max(gap / speed);
            }
        }
        (t0 < t1).then_some((t0, t1, flat))
    }

    /// The bottom and top of it over a point on the map, and whether you could stand on the top.
    pub fn span(&self, p: Vec2) -> Option<(f32, f32, bool)> {
        self.through(Vec3::new(p.x, 0.0, p.y), Vec3::Y, 0.0)
    }

    /// How far along `d` from `a` it is, 0 to 1, if it is in the way at all.
    pub fn ahead(&self, a: Vec3, d: Vec3, margin: f32) -> Option<f32> {
        self.through(a, d, margin).filter(|(t0, ..)| (0.0..=1.0).contains(t0)).map(|t| t.0)
    }

    /// The way out sideways for someone `r` wide standing from `feet` to `head`, if they are in it.
    pub fn push(&self, at: Vec2, feet: f32, head: f32, r: f32) -> Option<Vec2> {
        if feet >= self.hi.y - 1e-3 || head <= self.lo.y + 1e-3 {
            return None;
        }
        // The corners first: past them, this is the only way that counts.
        let (near, inside) = self.nearest(at);
        let mut best = (f32::MAX, Vec2::ZERO);
        if !inside {
            let off = at - near;
            let gap = off.length() - r;
            if gap >= 0.0 {
                return None;
            }
            best = (-gap, off.normalize_or(Vec2::X));
        }
        for (n, e) in &self.planes {
            // The part of them that is deepest in.
            let y = if n.y > 0.0 { feet } else { head };
            let level = n.xz().length();
            let gap = n.dot(Vec3::new(at.x, y, at.y)) - r * level - e;
            if gap >= 0.0 {
                return None;
            }
            if level > 0.3 && -gap / level < best.0 {
                best = (-gap / level, n.xz() / level);
            }
        }
        (best.0 < f32::MAX).then_some(best.1 * best.0)
    }

    /// The closest place on the map that is under it, and whether that is right here.
    pub fn nearest(&self, p: Vec2) -> (Vec2, bool) {
        let mut best = (f32::MAX, p);
        let mut inside = true;
        for (i, a) in self.outline.iter().enumerate() {
            let e = self.outline[(i + 1) % self.outline.len()] - *a;
            inside &= e.perp_dot(p - *a) >= 0.0;
            let q = *a + e * ((p - *a).dot(e) / e.length_squared().max(1e-9)).clamp(0.0, 1.0);
            if q.distance_squared(p) < best.0 {
                best = (q.distance_squared(p), q);
            }
        }
        if inside { (p, true) } else { (best.1, false) }
    }
}

/// The convex outline of some points, by Andrew's monotone chain.
fn around(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup_by(|a, b| a.distance_squared(*b) < 1e-8);
    let half = |points: &mut dyn Iterator<Item = &Vec2>| {
        let mut out: Vec<Vec2> = vec![];
        for q in points {
            while out.len() > 1 && (out[out.len() - 1] - out[out.len() - 2]).perp_dot(*q - out[out.len() - 1]) <= 1e-7 {
                out.pop();
            }
            out.push(*q);
        }
        out.pop();
        out
    };
    let mut all = half(&mut p.iter());
    all.extend(half(&mut p.iter().rev()));
    all
}
