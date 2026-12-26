//! The shapes that hit and get hit: spherocylinders, a line with a radius.

use glam::{Mat3, Vec3};

/// A spherocylinder from `a` to `b`. Its round part may be an ellipsoid, when what it belongs to is
/// stretched.
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub a: Vec3,
    pub b: Vec3,
    /// Half the size of the round part along each column of `axes`.
    pub half: Vec3,
    pub axes: Mat3,
    round: bool,
}

/// The closest points of the segments ab and cd.
fn closest(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> (Vec3, Vec3) {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv, uw, vw) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let den = uu * vv - uv * uv;
    let mut s = if den > 1e-9 {
        ((uv * vw - vv * uw) / den).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = if vv > 1e-9 { (uv * s + vw) / vv } else { 0.0 };
    if vv <= 1e-9 || !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = if uu > 1e-9 { ((uv * t - uw) / uu).clamp(0.0, 1.0) } else { 0.0 };
    }
    (a + u * s, c + v * t)
}

/// The point of a solid ellipsoid around the origin that is closest to `p`.
fn onto(p: Vec3, half: Vec3) -> Vec3 {
    if (p / half).length_squared() <= 1.0 {
        return p;
    }
    if half.x == half.y && half.y == half.z {
        return p.normalize() * half.x;
    }
    // Newton's method from the left, which only ever climbs toward the answer.
    let (e, mut l) = (half * half, 0.0);
    for _ in 0..12 {
        let k = half * p / (e + l);
        let slope = -2.0 * (k * k / (e + l)).element_sum();
        let step = (k.length_squared() - 1.0) / slope;
        l -= step;
        if step.abs() < 1e-7 {
            break;
        }
    }
    e * p / (e + l)
}

/// The perpendicular directions a linear map stretches along, by turning away what is off the
/// diagonal of its square (Jacobi's method).
fn axes_of(m: Mat3) -> (Mat3, Vec3) {
    let mut s = m * m.transpose();
    let mut axes = Mat3::IDENTITY;
    for _ in 0..5 {
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let off = s.col(j)[i];
            if off.abs() < 1e-10 {
                continue;
            }
            let k = (s.col(j)[j] - s.col(i)[i]) / (2.0 * off);
            let t = k.signum() / (k.abs() + (k * k + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let mut r = Mat3::IDENTITY;
            r.col_mut(i)[i] = c;
            r.col_mut(j)[j] = c;
            r.col_mut(j)[i] = t * c;
            r.col_mut(i)[j] = -t * c;
            s = r.transpose() * s * r;
            axes *= r;
        }
    }
    let size = Vec3::new(s.x_axis.x, s.y_axis.y, s.z_axis.z).max(Vec3::splat(1e-6));
    (axes, Vec3::new(size.x.sqrt(), size.y.sqrt(), size.z.sqrt()))
}

impl Solid {
    pub fn round(a: Vec3, b: Vec3, radius: f32) -> Self {
        Self {
            a,
            b,
            half: Vec3::splat(radius),
            axes: Mat3::IDENTITY,
            round: true,
        }
    }

    /// `shape` turns a ball of one metre into the round part.
    pub fn new(a: Vec3, b: Vec3, shape: Mat3) -> Self {
        let (axes, half) = axes_of(shape);
        Self {
            a,
            b,
            half,
            axes,
            round: false,
        }
    }

    fn onto(&self, p: Vec3) -> Vec3 {
        if self.round {
            return onto(p, self.half);
        }
        self.axes * onto(self.axes.transpose() * p, self.half)
    }

    /// How far the segment pq is from the surface, and the point of the surface nearest to it.
    fn gap(&self, p: Vec3, q: Vec3) -> (f32, Vec3) {
        let (mut on, mut core) = closest(p, q, self.a, self.b);
        let mut out = self.onto(on - core);
        if !self.round {
            // Each round moves to the nearest point of the other shape.
            for _ in 0..12 {
                let was = out;
                (on, core) = closest(p, q, self.a + out, self.b + out);
                core -= out;
                out = self.onto(on - core);
                if was.distance_squared(out) < 1e-8 {
                    break;
                }
            }
        }
        ((on - core - out).length(), core + out)
    }

    /// Move a capsule from where it was to where it is, and find when (0 to 1) and where it first
    /// touches. It never steps further than the gap that is left, so nothing is skipped.
    pub fn swept(&self, was: [Vec3; 2], now: [Vec3; 2], radius: f32) -> Option<(f32, Vec3)> {
        let speed = was[0].distance(now[0]).max(was[1].distance(now[1]));
        let (mut t, mut point) = (0.0, Vec3::ZERO);
        for _ in 0..32 {
            let (gap, p) = self.gap(was[0].lerp(now[0], t), was[1].lerp(now[1], t));
            point = p;
            if gap <= radius + 1e-3 {
                return Some((t, p));
            }
            if t >= 1.0 || speed < 1e-6 {
                return None;
            }
            t = (t + (gap - radius) / speed).min(1.0);
        }
        // Still creeping closer: a graze.
        Some((t, point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    const fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn post(scale: Vec3) -> Solid {
        Solid::new(v(0.0, 0.5, 0.0), v(0.0, 1.5, 0.0), Mat3::from_diagonal(scale * 0.3))
    }

    #[test]
    fn a_fast_hit_does_not_skip_through() {
        let h = Solid::round(v(0.0, 0.5, 0.0), v(0.0, 1.5, 0.0), 0.3);
        let (was, now) = ([v(-0.4, 1.0, -5.0), v(0.4, 1.0, -5.0)], [v(-0.4, 1.0, 5.0), v(0.4, 1.0, 5.0)]);
        let (t, p) = h.swept(was, now, 0.1).unwrap();
        assert!((t - 0.46).abs() < 1e-3, "{t}");
        assert!(p.distance(v(0.0, 1.0, -0.3)) < 1e-2, "{p}");
        assert!(h.swept(now, now, 0.1).is_none());
    }

    #[test]
    fn a_swing_is_swept_too() {
        // From the right side round to the left, passing in front where the post stands.
        let h = Solid::round(v(0.0, 0.5, 1.0), v(0.0, 1.5, 1.0), 0.3);
        let (was, now) = ([v(0.5, 1.0, 0.2), v(1.5, 1.0, 0.8)], [v(-0.5, 1.0, 0.2), v(-1.5, 1.0, 0.8)]);
        assert!(h.swept(was, now, 0.1).is_some());
        assert!(h.swept(was, was, 0.1).is_none() && h.swept(now, now, 0.1).is_none());
    }

    #[test]
    fn stretching_goes_only_one_way() {
        let h = post(v(2.0, 1.0, 0.5));
        let near = |p: Vec3| h.swept([p; 2], [p; 2], 0.1).is_some();
        assert!(near(v(0.69, 1.0, 0.0)) && !near(v(0.71, 1.0, 0.0)));
        assert!(near(v(0.0, 1.0, 0.24)) && !near(v(0.0, 1.0, 0.26)));
        assert!(near(v(0.0, 1.89, 0.0)) && !near(v(0.0, 1.91, 0.0)));
    }

    #[test]
    fn a_turned_and_stretched_ball_is_still_found() {
        // Stretch, turn and stretch again: the axes are no longer those of either.
        let m = Mat3::from_diagonal(v(1.3, 0.7, 1.0)) * Mat3::from_quat(Quat::from_rotation_z(0.6)) * Mat3::from_diagonal(v(0.5, 0.2, 0.3));
        let (axes, half) = axes_of(m);
        for d in [Vec3::X, Vec3::Y, Vec3::Z, v(0.6, 0.0, 0.8), v(0.48, 0.6, 0.64)] {
            let on = axes.transpose() * (m * d) / half;
            assert!((on.length() - 1.0).abs() < 1e-3, "{on}");
        }
    }

    #[test]
    fn the_nearest_point_matches_a_search() {
        let half = v(0.4, 0.22, 0.15);
        let h = Solid::new(v(-0.1, 0.6, 0.1), v(0.2, 1.3, -0.2), Mat3::from_diagonal(half));
        for (p, q) in [
            (v(0.9, 0.2, 0.9), v(0.4, 1.9, 0.7)),
            (v(-1.0, 1.0, 0.3), v(1.0, 1.8, 0.8)),
            (v(0.1, 2.2, -0.4), v(0.1, 2.0, 0.9)),
        ] {
            let mut best = f32::MAX;
            for i in 0..=60 {
                for j in 0..=60 {
                    let d = p.lerp(q, i as f32 / 60.0) - h.a.lerp(h.b, j as f32 / 60.0);
                    best = best.min(d.distance(onto(d, half)));
                }
            }
            let got = h.gap(p, q).0;
            assert!((got - best).abs() < 4e-3, "{got} {best}");
        }
    }
}
