//! Levels: what they are made of ([`part`]), reading them ([`load`]), walking about in them
//! ([`walk`]), what happens in them ([`live`]) and finding mistakes in them ([`check`]).
//! Nothing in here draws, so all of it can be tested.

pub mod check;
pub mod hull;
pub mod live;
pub mod load;
pub mod part;
pub mod walk;

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use hull::{Hull, WALKABLE};
use part::Air;
use std::collections::BTreeMap;

/// The highest step you walk up without jumping.
pub const STEP: f32 = 0.32;

#[derive(Clone, Default, Debug)]
pub struct Level {
    pub name: String,
    pub air: Air,
    pub solids: Vec<Solid>,
    pub ground: Vec<Terrain>,
    pub spots: BTreeMap<String, Spot>,
    pub things: Vec<Thing>,
    pub lights: Vec<Light>,
    /// What was wrong with the file, in words for whoever made it.
    pub problems: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub pos: Vec3,
    pub facing: Vec2,
}

#[derive(Clone, Debug)]
pub enum Shape {
    Box(Vec3, Vec3),
    Hull(Hull),
}

#[derive(Clone, Debug)]
pub struct Solid {
    pub name: String,
    pub shape: Shape,
    pub wall_jump: bool,
    pub blocks_camera: bool,
    pub ledge: bool,
    /// The door it belongs to, by its place in `things`.
    pub door: Option<usize>,
    /// Not there for now: its door is open.
    pub gone: bool,
}

/// Anything else with a part on it: zones, exits, doors, items, rings, and what the game adds.
#[derive(Clone, Debug)]
pub struct Thing {
    pub name: String,
    /// Which node of the file it is.
    pub node: usize,
    pub pos: Vec3,
    pub facing: Vec2,
    /// The room it takes up, if it has any.
    pub shape: Option<Shape>,
    /// Its parts as they were written.
    pub parts: serde_json::Map<String, serde_json::Value>,
}

impl Thing {
    pub fn part<T: serde::de::DeserializeOwned + bevy::reflect::TypePath>(&self) -> Option<T> {
        serde_json::from_value(self.parts.get(T::type_path())?.clone()).ok()
    }

    pub fn holds(&self, p: Vec3) -> bool {
        match &self.shape {
            Some(Shape::Box(lo, hi)) => p.cmpge(*lo).all() && p.cmple(*hi).all(),
            Some(Shape::Hull(h)) => h.span(p.xz()).is_some_and(|(lo, hi, _)| (lo..=hi).contains(&p.y)),
            None => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightKind {
    /// Brightness in lux.
    Sun,
    /// Brightness in lumens.
    Lamp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    pub pos: Vec3,
    /// The way it shines.
    pub dir: Vec3,
    pub color: Vec3,
    pub power: f32,
    pub range: f32,
    pub shadow: bool,
}

/// A mesh to stand on, sorted into squares of the map so finding what is under you is quick.
#[derive(Clone, Default, Debug)]
pub struct Terrain {
    triangles: Vec<[Vec3; 3]>,
    from: Vec2,
    size: [usize; 2],
    cells: Vec<Vec<u32>>,
}

/// Metres across one square.
const CELL: f32 = 1.0;

impl Terrain {
    pub fn new(points: &[Vec3], triangles: &[[usize; 3]]) -> Self {
        // Its own undersides and walls are nothing to stand on.
        let up = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().y > 0.05;
        let triangles: Vec<_> = triangles.iter().map(|t| t.map(|i| points[i])).filter(up).collect();
        let all = || triangles.iter().flatten().map(|p| p.xz());
        let from = all().reduce(Vec2::min).unwrap_or_default();
        let to = all().reduce(Vec2::max).unwrap_or_default();
        let size = ((to - from) / CELL).as_uvec2().to_array().map(|n| n as usize + 1);
        let mut cells = vec![vec![]; size[0] * size[1]];
        for (i, t) in triangles.iter().enumerate() {
            let at = |p: Vec2| ((p - from) / CELL).as_uvec2().to_array().map(|n| n as usize);
            let [x0, y0] = at(t[0].xz().min(t[1].xz()).min(t[2].xz()));
            let [x1, y1] = at(t[0].xz().max(t[1].xz()).max(t[2].xz()));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    cells[y * size[0] + x].push(i as u32);
                }
            }
        }
        Self {
            triangles,
            from,
            size,
            cells,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Every height it has at a point on the map.
    fn at(&self, p: Vec2) -> impl Iterator<Item = f32> + '_ {
        let g = ((p - self.from) / CELL).floor();
        let inside = g.x >= 0.0 && g.y >= 0.0 && (g.x as usize) < self.size[0] && (g.y as usize) < self.size[1];
        let cell = inside.then(|| &self.cells[g.y as usize * self.size[0] + g.x as usize]);
        cell.into_iter().flatten().filter_map(move |i| {
            let [a, b, c] = self.triangles[*i as usize];
            let (u, v, w) = (b.xz() - a.xz(), c.xz() - a.xz(), p - a.xz());
            let whole = u.perp_dot(v);
            let (s, t) = (w.perp_dot(v) / whole, u.perp_dot(w) / whole);
            // A hair over the edge, so nobody falls between two triangles.
            (s >= -1e-4 && t >= -1e-4 && s + t <= 1.0002).then_some(a.y + (b.y - a.y) * s + (c.y - a.y) * t)
        })
    }

    /// The share of it that is too steep to walk on.
    pub fn steep(&self) -> f32 {
        let area = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
        let all: f32 = self.triangles.iter().map(|t| area(t).length()).sum();
        let steep = self.triangles.iter().map(area).filter(|n| n.normalize_or_zero().y < WALKABLE);
        steep.map(Vec3::length).sum::<f32>() / all.max(1e-6)
    }
}

impl Level {
    pub fn spot(&self, name: &str) -> Vec3 {
        self.at(name).pos
    }

    pub fn at(&self, name: &str) -> Spot {
        *self
            .spots
            .get(name)
            .unwrap_or_else(|| panic!("the level {} has no spot called {name}", self.name))
    }

    pub fn solid(&self) -> impl Iterator<Item = &Solid> {
        self.solids.iter().filter(|s| !s.gone)
    }

    fn boxes(&self) -> impl Iterator<Item = (Vec3, Vec3, bool)> + '_ {
        self.solid().filter_map(|s| match s.shape {
            Shape::Box(lo, hi) => Some((lo, hi, s.wall_jump)),
            Shape::Hull(_) => None,
        })
    }

    fn hulls(&self) -> impl Iterator<Item = (&Hull, bool)> {
        self.solid().filter_map(|s| match &s.shape {
            Shape::Hull(h) => Some((h, s.wall_jump)),
            Shape::Box(..) => None,
        })
    }

    /// The ground under someone at `p`, hills and slopes: the highest that is not above their knees.
    pub fn floor(&self, p: Vec3) -> Option<f32> {
        let slopes = self.hulls().filter_map(|(h, _)| h.span(p.xz()).filter(|s| s.2).map(|s| s.1));
        self.ground
            .iter()
            .flat_map(|g| g.at(p.xz()))
            .chain(slopes)
            .filter(|h| *h <= p.y + STEP * 1.5)
            .reduce(f32::max)
    }

    /// Which way it climbs, in metres up per metre along x and z.
    pub fn slope(&self, p: Vec3) -> Vec2 {
        let side = |d: Vec3| Some((self.floor(p + d)? - self.floor(p - d)?) / (2.0 * d.length()));
        side(Vec3::X * 0.2)
            .zip(side(Vec3::Z * 0.2))
            .map_or(Vec2::ZERO, |(x, z)| Vec2::new(x, z).clamp_length_max(1.0))
    }

    /// How far you can see from `a` toward `b`, 0 to 1.
    pub fn sight(&self, a: Vec3, b: Vec3, margin: f32) -> f32 {
        let d = b - a;
        let mut best: f32 = 1.0;
        for s in self.solid().filter(|s| s.blocks_camera) {
            match &s.shape {
                Shape::Box(lo, hi) => {
                    let (lo, hi) = (*lo - margin, *hi + margin);
                    let (mut t0, mut t1) = (0.0f32, 1.0f32);
                    for i in 0..3 {
                        if d[i].abs() < 1e-6 {
                            if a[i] < lo[i] || a[i] > hi[i] {
                                t0 = 2.0;
                            }
                            continue;
                        }
                        let (p, q) = ((lo[i] - a[i]) / d[i], (hi[i] - a[i]) / d[i]);
                        t0 = t0.max(p.min(q));
                        t1 = t1.min(p.max(q));
                    }
                    if t0 <= t1 && t0 > 0.0 {
                        best = best.min(t0);
                    }
                }
                Shape::Hull(h) => best = h.ahead(a, d, margin).map_or(best, |t| best.min(t)),
            }
        }
        // Stay out of the hills too.
        const PARTS: u32 = 16;
        for i in 1..=PARTS {
            let t = best * i as f32 / PARTS as f32;
            let p = a + d * t;
            if self.floor(Vec3::new(p.x, a.y, p.z)).is_some_and(|h| p.y < h + margin) {
                return t - best / PARTS as f32;
            }
        }
        best
    }

    /// Move the whole of it, so that something else is in the middle of the world.
    pub fn shift(&mut self, by: Vec3) {
        let shape = |s: &mut Shape| match s {
            Shape::Box(lo, hi) => (*lo, *hi) = (*lo + by, *hi + by),
            Shape::Hull(h) => h.shift(by),
        };
        self.solids.iter_mut().for_each(|s| shape(&mut s.shape));
        for g in &mut self.ground {
            g.from += by.xz();
            g.triangles.iter_mut().flatten().for_each(|p| *p += by);
        }
        self.spots.values_mut().for_each(|s| s.pos += by);
        for t in &mut self.things {
            t.pos += by;
            t.shape.iter_mut().for_each(shape);
        }
        self.lights.iter_mut().for_each(|l| l.pos += by);
        self.air.bottom += by.y;
    }
}
