//! Where a fight happens: a floating round stage with platforms you can jump up through, or a walled
//! ring on solid ground, which has no edge to fall from. Everything is measured from the middle of
//! the floor. A stage is plain data, so levels can bring their own.

use crate::ecb::Ecb;
use glam::{Vec2, Vec3};
use serde::{Serialize, Serializer};
use std::ops::Deref;
use std::sync::{Arc, LazyLock};

/// A round platform. The top surface is at `at.y`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Disc {
    pub at: Vec3,
    pub radius: f32,
    /// Whether you can hang from its edge.
    pub ledge: bool,
}

impl Disc {
    /// Whether a point is over or under it, somewhere.
    fn spans(&self, p: Vec3) -> bool {
        Vec2::new(p.x - self.at.x, p.z - self.at.z).length() <= self.radius
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stage {
    pub radius: f32,
    /// A ring with a wall round it, on the ground. Nobody falls: enough damage ends it.
    pub walled: bool,
    /// Whether you can hang from the edge of the main floor.
    pub ledge: bool,
    pub platforms: Vec<Disc>,
    /// Past these a fighter loses a stock. `bottom` is how far down.
    pub side: f32,
    pub top: f32,
    pub bottom: f32,
}

/// The stage of one fight, shared by everyone in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Arena(Arc<Stage>);

impl Deref for Arena {
    type Target = Stage;
    fn deref(&self) -> &Stage {
        &self.0
    }
}

impl Serialize for Arena {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.as_ref().serialize(s)
    }
}

impl From<Stage> for Arena {
    fn from(s: Stage) -> Self {
        Self(Arc::new(s))
    }
}

impl Default for Arena {
    fn default() -> Self {
        Self::floating()
    }
}

/// How thick the main slab is.
const THICK: f32 = 1.2;
/// Both fighters start this far from the middle.
pub const START: f32 = 4.0;

impl Arena {
    /// As a fight along `line` sees it.
    pub fn along(&self, line: Vec2) -> Self {
        self.cut(line).into()
    }

    /// The one built in.
    pub fn floating() -> Self {
        static ONE: LazyLock<Arena> = LazyLock::new(|| {
            // Fights go along Z.
            let disc = |y, z| Disc {
                at: Vec3::new(0.0, y, z),
                radius: 2.3,
                ledge: true,
            };
            Arena::from(Stage {
                radius: 11.0,
                walled: false,
                ledge: true,
                platforms: vec![disc(3.1, -5.4), disc(3.1, 5.4), disc(5.9, 0.0)],
                side: 27.0,
                top: 21.0,
                bottom: 13.0,
            })
        });
        ONE.clone()
    }

    pub fn ring(radius: f32) -> Self {
        Self::from(Stage {
            radius,
            walled: true,
            ledge: false,
            platforms: vec![],
            side: f32::MAX,
            top: f32::MAX,
            bottom: f32::MAX,
        })
    }
}

impl Stage {
    /// What of it lies on a line through the middle. The rest is only scenery.
    fn cut(&self, line: Vec2) -> Self {
        let on = |d: &Disc| {
            let at = Vec2::new(d.at.x, d.at.z);
            let (along, off) = (at.dot(line), at.perp_dot(line).abs());
            if off < 1e-3 {
                return Some(*d);
            }
            let half = (d.radius * d.radius - off * off).max(0.0).sqrt();
            (half >= 0.6).then(|| Disc {
                at: Vec3::new(line.x * along, d.at.y, line.y * along),
                radius: half,
                ..*d
            })
        };
        Self {
            platforms: self.platforms.iter().filter_map(on).collect(),
            ..self.clone()
        }
    }

    /// Why this cannot be fought on, if it cannot.
    pub fn problem(&self) -> Option<String> {
        let all = [self.radius, self.side, self.top, self.bottom];
        if all.iter().any(|x| !x.is_finite()) || self.platforms.iter().any(|p| !p.at.is_finite() || !p.radius.is_finite()) {
            return Some("a number is not a number".into());
        }
        if self.radius < START + 1.5 {
            return Some(format!(
                "the floor is {} m across the middle, fighters start {START} m from it and need at least {} m",
                self.radius,
                START + 1.5
            ));
        }
        if self.walled {
            return None;
        }
        if self.side < self.radius + 6.0 || self.top < 10.0 || self.bottom < 6.0 {
            return Some("the borders are too close to come back from: side at least the floor and 6 m, top 10, bottom 6".into());
        }
        if self.platforms.len() > 32 {
            return Some("more than 32 platforms".into());
        }
        for p in &self.platforms {
            if p.at.y < 2.3 {
                return Some(format!("the platform at {} is too low to stand under", p.at));
            }
            if p.at.y > self.top - 6.0 || Vec2::new(p.at.x, p.at.z).length() + p.radius > self.side - 4.0 {
                return Some(format!("the platform at {} is too close to the border", p.at));
            }
            if p.radius < 0.6 {
                return Some(format!("the platform at {} is too small to stand on", p.at));
            }
        }
        None
    }

    /// Where a fighter comes back in: over the highest platform.
    pub fn entry(&self) -> f32 {
        self.platforms.iter().map(|p| p.at.y).fold(0.0, f32::max) + 3.4
    }

    pub fn over_main(&self, p: Vec3) -> bool {
        self.walled || Vec2::new(p.x, p.z).length() <= self.radius
    }

    /// The main floor as something to hang from.
    pub fn floor_disc(&self) -> Disc {
        Disc {
            at: Vec3::ZERO,
            radius: self.radius,
            ledge: self.ledge && !self.walled,
        }
    }

    /// Everything you can hang from.
    pub fn ledges(&self) -> impl Iterator<Item = Disc> + '_ {
        std::iter::once(self.floor_disc())
            .chain(self.platforms.iter().copied())
            .filter(|d| d.ledge)
    }

    /// Height of the surface that something falling from `from` to `to` lands on: the bottom of a
    /// fighter's diamond, wherever it was and is now. `lip` is how far below the edge of the main floor
    /// still counts.
    pub fn landing(&self, from: Vec3, to: Vec3, lip: f32, skip_platforms: bool) -> Option<f32> {
        if self.walled {
            return (to.y <= 0.0).then_some(0.0);
        }
        if !skip_platforms {
            let hit = |d: &&Disc| d.spans(to) && from.y >= d.at.y - 1e-3 && to.y <= d.at.y;
            // The first one on the way down.
            if let Some(d) = self.platforms.iter().filter(hit).max_by(|a, b| a.at.y.total_cmp(&b.at.y)) {
                return Some(d.at.y);
            }
        }
        (self.over_main(to) && from.y >= -lip && to.y <= 0.0).then_some(0.0)
    }

    /// The highest surface at or below `p`.
    pub fn floor(&self, p: Vec3) -> f32 {
        let under = self.platforms.iter().filter(|d| p.y >= d.at.y - 0.05 && d.spans(p));
        under.map(|d| d.at.y).fold(0.0, f32::max)
    }

    /// Whether there is still ground under a fighter standing at `p`.
    pub fn supported(&self, p: Vec3) -> bool {
        if p.y.abs() < 1e-2 || self.walled {
            return self.over_main(p);
        }
        self.platforms.iter().any(|d| (p.y - d.at.y).abs() < 1e-2 && d.spans(p))
    }

    /// The main stage is a slab: nobody flies up through it or into its side. True if a head hit the
    /// underside, which ends a jump. The side only ever pushes sideways.
    pub fn keep_out(&self, from: Vec3, to: &mut Vec3, was: &Ecb, ecb: &Ecb) -> bool {
        let height = ecb.high;
        if self.walled {
            return false;
        }
        if self.over_main(*to) && from.y + height <= -THICK + 0.05 && to.y + height > -THICK {
            to.y = -THICK - height;
            return true;
        }
        // Coming down onto it from above, however fast, is landing.
        if self.over_main(*to) && from.y + was.low >= 0.0 && to.y < from.y {
            return false;
        }
        // Side of the slab.
        let flat = Vec2::new(to.x, to.z);
        // Narrower toward the feet, so he slides up over the edge.
        let near = self.radius + ecb.width(-THICK - to.y, -ecb.lip - to.y);
        if to.y + ecb.low < -ecb.lip && to.y + height > -THICK && flat.length() < near {
            let out = flat.normalize_or(Vec2::X) * near;
            (to.x, to.z) = (out.x, out.y);
        }
        false
    }

    /// Keep a fighter inside the ring. Returns the way the wall pushes, if it was touched.
    pub fn fence(&self, p: &mut Vec3) -> Option<Vec2> {
        let flat = Vec2::new(p.x, p.z);
        if !self.walled || flat.length() <= self.radius {
            return None;
        }
        let out = flat.normalize();
        (p.x, p.z) = (out.x * self.radius, out.y * self.radius);
        Some(-out)
    }

    pub fn out_of_bounds(&self, p: Vec3) -> bool {
        !self.walled && (Vec2::new(p.x, p.z).length() > self.side || p.y > self.top || p.y < -self.bottom)
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.extend([u8::from(self.walled), u8::from(self.ledge), self.platforms.len() as u8]);
        let own = [self.radius, self.side, self.top, self.bottom];
        let discs = self.platforms.iter().flat_map(|d| [d.at.x, d.at.y, d.at.z, d.radius]);
        out.extend(own.into_iter().chain(discs).flat_map(f32::to_le_bytes));
        out.extend(self.platforms.iter().map(|d| u8::from(d.ledge)));
    }

    pub(crate) fn read(data: &[u8]) -> Option<(Self, &[u8])> {
        let ([walled, ledge, n], mut rest) = data.split_first_chunk::<3>()?;
        let mut next = || {
            let (x, more) = rest.split_first_chunk::<4>()?;
            rest = more;
            Some(f32::from_le_bytes(*x))
        };
        let [radius, side, top, bottom] = [next()?, next()?, next()?, next()?];
        let mut platforms = (0..*n)
            .map(|_| {
                Some(Disc {
                    at: Vec3::new(next()?, next()?, next()?),
                    radius: next()?,
                    ledge: false,
                })
            })
            .collect::<Option<Vec<Disc>>>()?;
        let (ledges, rest) = rest.split_at_checked(platforms.len())?;
        platforms.iter_mut().zip(ledges).for_each(|(p, l)| p.ledge = *l != 0);
        let s = Self {
            radius,
            walled: *walled != 0,
            ledge: *ledge != 0,
            platforms,
            side,
            top,
            bottom,
        };
        s.problem().is_none().then_some((s, rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_places_are_sound() {
        assert_eq!(Arena::floating().problem(), None);
        assert_eq!(Arena::ring(10.5).problem(), None);
    }

    #[test]
    fn stages_nobody_could_fight_on_are_refused() {
        let with = |f: fn(&mut Stage)| {
            let mut s = (*Arena::floating()).clone();
            f(&mut s);
            s.problem()
        };
        assert!(with(|s| s.radius = 3.0).is_some());
        assert!(with(|s| s.side = 12.0).is_some());
        assert!(with(|s| s.platforms[0].at.y = 1.0).is_some());
        assert!(with(|s| s.platforms[0].at.x = f32::NAN).is_some());
    }

    /// Of two platforms passed in one frame, the higher one catches you.
    #[test]
    fn you_land_on_the_first_thing_below_you() {
        let mut s = (*Arena::floating()).clone();
        let low = Disc {
            at: Vec3::new(0.0, 3.0, 0.0),
            radius: 2.0,
            ledge: true,
        };
        s.platforms = vec![
            low,
            Disc {
                at: Vec3::new(0.0, 3.3, 0.0),
                ..low
            },
        ];
        assert_eq!(s.landing(Vec3::Y * 3.5, Vec3::Y * 2.9, 0.35, false), Some(3.3));
    }
}
