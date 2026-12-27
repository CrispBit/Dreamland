//! What a fighter bumps into the stage with: a diamond, as in Melee (its "environmental collision box").
//! The bottom follows the feet, so pulling them up lands you later and a little higher; the top follows
//! the head.
//!
//! Melee's diamond remembers. Its bottom is held still for a while after some moves, and it takes its
//! size from whatever animation is being left, so the same ledgedash works or fails by how the ledge was
//! grabbed. This one has no memory: it is that of the pose the current action is heading for, on this
//! frame of it, without spins. The same inputs from the same place always meet the stage the same way.

use crate::data::skeleton;
use crate::pose::{self, Manner};
use crate::skeleton::{BONES, Extra, Posed, Role, solve};
use crate::{Action, Fighter, Kind};
use glam::Vec2;
use serde::Serialize;
use std::sync::LazyLock;

/// Heights from the fighter's position, and half the width, which is widest in the middle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Ecb {
    pub low: f32,
    pub high: f32,
    pub wide: f32,
    /// How far below the edge of the main floor the bottom may be and still go up over it.
    pub lip: f32,
}

/// However far the feet are pulled up, the bottom goes no higher than this.
const TUCK: f32 = 0.4;
/// The same for everyone and every move, so nobody snags on an edge with an elbow.
const WIDE: f32 = 0.3;
const LIP: f32 = 0.35;
/// An air dodge goes over from lower, so one a frame early is still a ledgedash.
const DODGE_LIP: f32 = 0.6;

/// The lowest foot and the head of a pose.
fn ends(kind: Kind, p: &pose::Pose) -> (f32, f32) {
    let (bones, hips) = skeleton(kind);
    let x = Extra {
        spin: Default::default(),
        rotor: 0.0,
        phase: 0.0,
        slope: Vec2::ZERO,
    };
    let mut out = [Posed::REST; BONES];
    solve(bones, hips, p, &x, &mut out);
    let (mut foot, mut head) = (f32::MAX, f32::MIN);
    for (b, q) in bones.iter().zip(&out) {
        head = head.max(q.pos.y);
        if matches!(b.role, Role::Foot(_)) {
            foot = foot.min(q.pos.y);
        }
    }
    (foot, head)
}

impl Ecb {
    /// On the ground it always reaches from the floor to the top of the head.
    pub fn standing(kind: Kind) -> Self {
        Self {
            low: 0.0,
            high: kind.stats().height,
            wide: WIDE,
            lip: LIP,
        }
    }

    pub fn of(f: &Fighter) -> Self {
        let whole = Self::standing(f.kind);
        match f.action {
            // Into the floor it should slide at once.
            Action::AirDodge { .. } if !f.grounded => return Self { lip: DODGE_LIP, ..whole },
            Action::Ledge | Action::Climb { .. } => return whole,
            _ if f.grounded => return whole,
            _ => {}
        }
        static STANDING: LazyLock<[(f32, f32); 3]> =
            LazyLock::new(|| [Kind::Third, Kind::Robot, Kind::Flyer].map(|k| ends(k, &pose::stance(k, 0.0))));
        let (foot, head) = STANDING[f.kind as usize];
        let (f0, h0) = ends(f.kind, &pose::goal(f, Manner::Ready, 0.0, 0.0).pose);
        Self {
            low: (f0 - foot).clamp(0.0, TUCK),
            high: whole.high + (h0 - head).clamp(-0.5, 0.0),
            ..whole
        }
    }

    /// Half its width where it is widest between two heights, both from the fighter's position.
    pub fn width(&self, from: f32, to: f32) -> f32 {
        if to <= self.low || from >= self.high {
            return 0.0;
        }
        let half = (self.high - self.low) / 2.0;
        let middle = self.low + half;
        let off = (middle.clamp(from, to) - middle).abs();
        self.wide * (1.0 - off / half).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn it_is_widest_in_the_middle() {
        let e = Ecb {
            low: 0.2,
            high: 1.8,
            wide: 0.3,
            lip: LIP,
        };
        assert_eq!(e.width(0.0, 2.0), 0.3);
        assert!((e.width(0.0, 0.6) - 0.15).abs() < 1e-5);
        assert!((e.width(1.4, 9.0) - 0.15).abs() < 1e-5);
        assert_eq!(e.width(-1.0, 0.1), 0.0);
    }

    #[test]
    fn it_follows_the_feet_and_never_the_past() {
        for kind in [Kind::Third, Kind::Robot, Kind::Flyer] {
            let mut f = Fighter::new(kind, Vec3::Y * 5.0, Vec2::Y);
            assert_eq!(Ecb::of(&f), Ecb::standing(kind));
            f.grounded = false;
            f.action = Action::Air;
            let first = Ecb::of(&f);
            assert!(
                (0.0..=TUCK).contains(&first.low) && first.high > first.low + 0.8,
                "{kind:?} {first:?}"
            );
            // Whatever it was doing before, with its limbs wherever they were.
            f.action = Action::Ledge;
            (0..40).for_each(|_| f.pose(Manner::Ready));
            f.action = Action::Air;
            assert_eq!(Ecb::of(&f), first);
        }
    }
}
