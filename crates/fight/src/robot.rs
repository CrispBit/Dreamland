//! How the robots move. They have no arms and no face to speak of, so the shell does the acting: it bows,
//! rears back and butts, and the legs are either folded or straight. Every blow is a few poses that are
//! held, as the third's are (`art/moves.py`): gather, strike, go past it, come down low, stand.
//!
//! On the ground the shell is tilted with `chest`, never with `lean`, which would take the feet along.

use crate::data::MoveData;
use crate::fighter::flat;
use crate::num::Trig;
use crate::pose::{Blow, Goal, Pose, SPIKE, accent, airborne, smooth, stance};
use crate::{Action, Fighter, Kind, Move, Vec3};
use std::f32::consts::TAU;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// An ankle over a flat foot.
const FLAT: f32 = 0.13;
/// How far the feet point when it is up on its spikes.
const POINT: f32 = 1.2;

/// A foot that stands flat, up on its spike instead, which stays where it was.
fn tiptoe(foot: Vec3) -> Vec3 {
    let (s, c) = POINT.both();
    v(foot.x, SPIKE * s + FLAT * c, foot.z + SPIKE * (1.0 - c) + FLAT * s)
}

pub fn standing(t: f32) -> Pose {
    let sway = (t * 2.0).sine();
    Pose {
        hips: v(sway * 0.012, -0.11 + (t * 4.0).cosine() * 0.010, 0.0),
        lean: Vec3::ZERO,
        pelvis: Vec3::ZERO,
        chest: v(0.06 + (t * 4.0 - 0.8).cosine() * 0.016, 0.0, sway * 0.018),
        head: Vec3::ZERO,
        hands: [v(-0.5, 0.98, 0.34), v(0.5, 0.98, 0.34)],
        feet: [v(-0.27, FLAT, 0.13), v(0.27, FLAT, -0.15)],
        toes: [0.0; 2],
        fist: 0.0,
        elbows: 0.0,
        body: Vec3::ONE,
        fists: [1.0; 2],
        paws: [1.0; 2],
        tuck: 0.0,
    }
}

/// Off the ground: legs trail as it leaves, fold at the top, and reach for the floor.
pub fn falling(up: f32) -> Pose {
    let mut p = standing(0.0);
    let of = |rise: Vec3, top: Vec3, fall: Vec3| if up > 0.0 { top.lerp(rise, up) } else { top.lerp(fall, -up) };
    p.hips = Vec3::ZERO;
    p.chest = of(v(-0.12, 0.0, 0.0), v(0.14, 0.0, 0.0), v(0.02, 0.0, 0.0));
    p.feet = [
        of(v(-0.18, 0.16, -0.08), v(-0.27, 0.50, 0.16), v(-0.28, 0.22, 0.14)),
        of(v(0.18, 0.20, -0.20), v(0.27, 0.45, -0.04), v(0.28, 0.29, -0.10)),
    ];
    p.toes = [
        of(v(POINT, 0.0, 0.0), v(0.35, 0.0, 0.0), v(-0.05, 0.0, 0.0)).x,
        of(v(1.35, 0.0, 0.0), v(0.60, 0.0, 0.0), v(0.25, 0.0, 0.0)).x,
    ];
    p
}

/// Sat down on both feet: what everything heavy ends in.
fn sunk(rest: &Pose, deep: f32) -> Pose {
    let mut p = *rest;
    p.hips = v(0.0, -deep, 0.0);
    p.chest = v(deep * 0.9, 0.0, 0.0);
    p
}

fn blow(kind: Kind, m: Move, base: &Pose, rest: &Pose, grounded: bool) -> Blow {
    use Move::*;
    let (mut coil, mut hit) = (*base, *base);
    let mut low = if grounded { sunk(rest, 0.22) } else { *base };
    let mut past = None;
    match m {
        // *stab* *stab*. It sits back from the foot that goes out, so that the leg can be straight.
        Jab1 => {
            coil.hips = v(0.05, -0.12, -0.10);
            coil.chest = v(0.16, 0.20, 0.0);
            coil.feet = [v(-0.20, 0.52, 0.12), v(0.24, FLAT, -0.18)];
            coil.toes = [0.1, 0.0];
            hit.hips = v(0.05, -0.04, -0.16);
            hit.chest = v(-0.24, 0.22, 0.0);
            hit.feet = [v(-0.10, 0.78, 0.65), v(0.24, FLAT, -0.18)];
            let mut p = hit;
            p.chest.x = -0.05;
            p.feet[0] = v(-0.18, 0.48, 0.40);
            past = Some(p);
        }
        Jab2 | Jab3 => {
            coil.hips = v(-0.05, -0.12, -0.08);
            coil.chest = v(0.20, -0.25, 0.0);
            coil.feet = [v(-0.24, FLAT, -0.06), v(0.22, 0.56, -0.02)];
            coil.toes = [0.0, 0.2];
            hit.hips = v(-0.05, -0.01, -0.16);
            hit.chest = v(-0.32, -0.26, 0.0);
            hit.feet = [v(-0.24, FLAT, -0.06), v(0.10, 0.94, 0.67)];
            let mut p = hit;
            p.chest.x = -0.08;
            p.feet[1] = v(0.18, 0.55, 0.42);
            past = Some(p);
        }
        // Up under the chin, the shell thrown back against it. Then the foot is stamped down.
        ForwardTilt => {
            coil.hips = v(-0.04, -0.26, -0.14);
            coil.chest = v(0.36, -0.30, 0.0);
            coil.feet = [v(-0.18, FLAT, -0.02), v(0.26, 0.46, -0.16)];
            coil.toes = [0.0, 0.5];
            hit.hips = v(-0.05, 0.0, -0.05);
            hit.chest = v(-0.44, -0.18, 0.0);
            hit.feet = [v(-0.18, FLAT, -0.02), v(0.02, 1.06, 0.77)];
            hit.toes = [0.0, -0.20];
            let mut p = hit;
            p.chest.x = -0.20;
            p.feet[1] = v(0.14, 0.66, 0.60);
            past = Some(p);
            low = sunk(rest, 0.28);
            low.feet = [v(-0.24, FLAT, -0.06), v(0.26, FLAT, 0.20)];
        }
        // Sits deep, then throws itself forward with both points together, and drops on its back.
        ForwardSmash | Rush => {
            if m == Rush {
                coil.hips = v(0.0, 0.12, -0.10);
                coil.lean.x = -0.45;
                coil.feet = [v(-0.2, 0.46, 0.12), v(0.2, 0.46, 0.12)];
                coil.toes = [0.6; 2];
            } else {
                coil.hips = v(0.0, -0.44, -0.12);
                coil.chest = v(0.46, 0.0, 0.0);
            }
            hit.lean.x = -1.43;
            hit.chest = v(0.05, 0.0, 0.0);
            hit.hips = v(0.0, 0.01, 0.13);
            hit.feet = [v(-0.07, 0.12, 0.0), v(0.07, 0.12, 0.01)];
            hit.toes = [1.57; 2];
            let mut p = hit;
            if grounded {
                p.lean.x = -1.52;
                p.hips = v(0.0, -0.50, 0.06);
                p.feet = [v(-0.20, 0.30, 0.28), v(0.20, 0.24, 0.18)];
                p.toes = [0.7; 2];
                low = sunk(rest, 0.42);
            } else {
                p.lean.x = -0.9;
                p.feet = [v(-0.18, 0.26, 0.0), v(0.18, 0.26, 0.0)];
            }
            past = Some(p);
        }
        // From right down over its feet to right up on its points.
        UpTilt | UpSmash => {
            let all = if m == UpSmash { 0.48 } else { 0.40 };
            coil.hips = v(0.0, -all, -0.05);
            coil.chest = v(all * 1.25, 0.0, 0.0);
            hit.hips = v(0.0, 0.19, 0.08);
            hit.chest = v(-0.10, 0.0, 0.0);
            hit.feet = base.feet.map(tiptoe);
            if m == UpSmash {
                // This one takes it off the floor.
                hit.hips.z = 0.04;
                hit.feet = base.feet.map(|q| tiptoe(q) + v(q.x * -0.15, 0.09, 0.0));
            }
            hit.toes = [POINT; 2];
            let mut p = hit;
            p.hips.y = 0.10;
            p.chest.x = 0.10;
            past = Some(p);
            low = sunk(rest, 0.32);
        }
        Uair => {
            coil.hips = v(0.0, -0.16, 0.0);
            coil.chest = v(0.42, 0.0, 0.0);
            coil.feet = [v(-0.26, 0.50, 0.10), v(0.26, 0.50, 0.02)];
            hit.hips = v(0.0, 0.18, 0.0);
            hit.chest = v(-0.08, 0.0, 0.0);
            hit.feet = [v(-0.13, 0.28, -0.04), v(0.13, 0.32, -0.10)];
            hit.toes = [1.35; 2];
            if kind == Kind::Flyer {
                hit.lean.x = 0.495;
            }
        }
        // All of it into one leap, and then the legs come up under it.
        Rise => {
            coil.hips = v(0.0, -0.44, 0.0);
            coil.chest = v(0.40, 0.0, 0.0);
            hit.hips = v(0.0, 0.06, 0.0);
            hit.chest = v(-0.06, 0.0, 0.0);
            hit.feet = [v(-0.12, 0.15, -0.06), v(0.12, 0.19, -0.12)];
            hit.toes = [1.4; 2];
            let mut p = hit;
            p.chest.x = 0.16;
            p.feet = [v(-0.26, 0.48, 0.12), v(0.26, 0.44, 0.02)];
            p.toes = [0.5; 2];
            past = Some(p);
        }
        // Round on one foot, twice.
        DownTilt | DownSmash => {
            coil.hips = v(0.0, -0.32, 0.0);
            coil.chest = v(0.26, -0.45, 0.0);
            // Up on the one spike, right under it, or that would go round in a circle.
            let pivot = tiptoe(v(0.0, FLAT, -SPIKE));
            coil.feet = [pivot, v(0.26, 0.24, 0.08)];
            coil.toes = [POINT, 0.2];
            hit.hips = v(-0.10, -0.10, 0.0);
            hit.chest = v(-0.12, 0.0, -0.08);
            hit.feet = [pivot, v(0.06, 0.42, 0.70)];
            hit.toes = [POINT, -0.05];
            let mut p = hit;
            p.hips = v(-0.04, -0.24, 0.0);
            p.feet[1] = v(0.20, 0.22, 0.40);
            past = Some(p);
        }
        // Behind it, like a mule.
        Bair => {
            coil.chest = v(0.05, -0.30, 0.0);
            coil.feet = [v(-0.20, 0.55, 0.20), v(0.22, 0.48, 0.10)];
            coil.toes = [0.6, 0.6];
            hit.hips = v(0.0, 0.0, -0.02);
            hit.chest = v(0.58, 0.20, 0.0);
            hit.feet = [v(-0.12, 0.92, -0.86), v(0.24, 0.44, 0.10)];
            hit.toes = [2.3, 0.6];
        }
        // Both points straight down.
        Dair => {
            coil.hips = v(0.0, 0.10, 0.0);
            coil.chest = v(0.28, 0.0, 0.0);
            coil.feet = [v(-0.22, 0.58, 0.12), v(0.22, 0.58, 0.08)];
            coil.toes = [0.5; 2];
            hit.hips = v(0.0, 0.06, 0.0);
            hit.chest = v(-0.06, 0.0, 0.0);
            hit.feet = [v(-0.08, 0.18, 0.0), v(0.08, 0.18, 0.0)];
            hit.toes = [1.5; 2];
        }
        // One leg out. In the neutral one it sits back over the other, forward it is a leap.
        _ => {
            coil.chest = v(0.24, -0.2, 0.0);
            coil.feet = [v(-0.24, 0.50, 0.04), v(0.24, 0.58, -0.04)];
            coil.toes = [0.5, 0.3];
            hit.hips = v(-0.02, 0.0, -0.12);
            hit.chest = v(-0.26, -0.12, 0.0);
            hit.feet = [v(-0.25, 0.48, -0.06), v(0.04, 0.84, 0.70)];
            hit.toes = [0.7, 0.05];
            if m == Fair {
                hit.chest = v(0.30, -0.12, 0.0);
                hit.feet[0] = v(-0.18, 0.42, -0.62);
                hit.toes[0] = 1.5;
            }
        }
    }
    let past = past.unwrap_or_else(|| hit.lerp(base, 0.3));
    Blow { coil, hit, past, low }
}

pub fn attack(f: &Fighter, m: Move, d: &MoveData, t: f32) -> Goal {
    let frame = f.frame as f32;
    let rest = stance(f.kind, t);
    let base = if f.grounded { rest } else { airborne(f.kind, f.vel.y) };
    let b = blow(f.kind, m, &base, &rest, f.grounded);
    let first = d.hits.first().map_or(12, |h| h.frames.0) as f32;
    let last = d.hits.iter().map(|h| h.frames.1).max().unwrap_or(18) as f32;
    // The leap of the smash begins with its push, a frame before other blows.
    let leap = m == Move::ForwardSmash;
    let strike = first - if leap { 2.0 } else { 1.0 };
    let mut pose = b.at(&base, frame, (first, last, d.iasa as f32));
    if frame < strike && f.charge > 0 {
        let s = (t * 126.0).sine() * 0.010 * (1.0 + f.charge as f32 / 40.0);
        pose.hips.x += s;
        pose.chest.z += s * 2.0;
    } else if leap && frame >= strike && frame < first {
        let k = (frame - strike + 1.0) * 0.4;
        pose = b.coil.lerp(&b.hit, k);
        pose.lean.x = -0.8 * k;
        pose.chest.x = -0.3 * k;
        pose.feet = b.coil.feet.map(|q| q.lerp(q.with_y(FLAT), k) + v(0.0, 0.10 * k, 0.22 * k));
        pose.toes = [1.1 * k; 2];
    } else if m == Move::Rise && frame >= first && frame <= last {
        pose = b.hit.lerp(&b.past, smooth((frame - first) / (last - first) - 0.4, 0.6));
    }
    let mut spin = Vec3::ZERO;
    if matches!(m, Move::DownTilt | Move::DownSmash) {
        // The foot is in front and behind as each hit lands. The last of it runs out.
        spin.y = if frame < 22.0 {
            ((frame - 4.0) / 10.0).max(0.0)
        } else {
            1.8 + 0.2 * (1.0 - (1.0 - ((frame - 22.0) / 5.0).min(1.0)).powi(2))
        } * TAU;
    }
    Goal {
        pose,
        rate: if frame < strike { 0.85 } else { 1.0 },
        spin,
    }
}

/// Everything else in which they are not simply what `pose.rs` makes of everybody.
pub fn acting(f: &Fighter, t: f32) -> Option<Goal> {
    let frame = f.frame as f32;
    let rest = stance(f.kind, t);
    let mut p = rest;
    let rate = match f.action {
        Action::Idle => {
            let beat = t % 9.3;
            let load = accent(t % 4.4 - 0.36, 0.32, 0.14, 0.24);
            let scan = accent(beat - 0.83, 0.22, 0.66, 0.31) - 0.65 * accent(beat - 1.92, 0.22, 0.36, 0.62);
            let tip = accent(beat - 5.25, 0.42, 0.55, 0.25);
            let rock = (t * 2.0).sine();
            p.hips += v(0.042 * scan, 0.024 * rock - 0.06 * load, 0.042 * rock - 0.052 * load);
            p.chest += v(0.13 * load - 0.055 * rock - 0.12 * tip, 0.30 * scan, -0.085 * scan + 0.20 * tip);
            0.18
        }
        Action::Crouch => {
            p.hips.y = -0.42;
            p.chest = v(0.14 + (t * 4.0).cosine() * 0.015, 0.0, 0.0);
            p.feet = [v(-0.31, FLAT, 0.08), v(0.31, FLAT, -0.06)];
            0.45
        }
        Action::JumpSquat { .. } => {
            let up = smooth(frame - 1.5, f.stats().jump_squat as f32 - 1.0);
            let mut low = sunk(&rest, 0.40);
            low.chest.x = 0.42;
            let mut high = rest;
            high.hips = v(0.0, 0.12, 0.0);
            high.chest.x = -0.10;
            high.hips.z = 0.06;
            high.feet = rest.feet.map(tiptoe);
            high.toes = [POINT; 2];
            p = low.lerp(&high, up);
            0.8
        }
        Action::Land { .. } => {
            // Down at once, and up again slower.
            let deep = (0.6 + frame * 0.2).min(1.0) * (1.0 - smooth(frame - 3.0, 9.0));
            p = rest.lerp(&sunk(&rest, 0.40), deep);
            if frame < 2.0 { 0.5 } else { 0.8 }
        }
        Action::Skid => {
            p.hips = v(0.0, -0.28, -0.14);
            p.chest = v(-0.34, 0.0, 0.0);
            p.feet = [v(-0.25, FLAT, 0.34), v(0.27, FLAT, 0.10)];
            0.45
        }
        Action::RunTurn { to } if flat(f.vel).dot(to) <= 0.0 => {
            // Leaning back against the slide, already looking where it is off to.
            p.hips = v(0.0, -0.30, -0.12);
            p.chest = v(-0.26, -0.7, 0.10);
            p.feet = [v(-0.25, FLAT, 0.10), v(0.27, FLAT, 0.36)];
            0.5
        }
        Action::Air | Action::Helpless if f.kind == Kind::Robot => {
            let up = (f.vel.y / f.stats().full_hop).clamp(-1.0, 1.0);
            p = falling(up);
            let along = (flat(f.vel).dot(f.facing) / 0.12).clamp(-1.0, 1.4);
            p.lean.x = along * 0.16;
            if f.fast_fall {
                p.chest.x = -0.05;
                p.feet = [v(-0.12, 0.14, 0.02), v(0.12, 0.18, -0.06)];
                p.toes = [1.4; 2];
                0.4
            } else if f.flip != 0 && frame < 12.0 {
                // Kicks off the air: folded up first, then both legs straight down.
                let mut q = p;
                let kick = smooth(frame - 4.0, 3.0);
                q.chest.x = 0.35 * (1.0 - kick);
                q.feet = [v(-0.24, 0.60, 0.10), v(0.24, 0.56, 0.02)].map(|a| a.lerp(v(a.x * 0.6, 0.14, -0.08), kick));
                q.toes = [0.5 + 0.8 * kick; 2];
                p = q.lerp(&p, smooth(frame - 8.0, 4.0));
                0.55
            } else {
                0.26
            }
        }
        Action::SpotDodge => {
            // Turns its narrow side to them and pulls back.
            let k = smooth(frame, 4.0) * (1.0 - smooth(frame - 14.0, 8.0));
            p.hips = rest.hips.lerp(v(0.0, -0.24, -0.20), k);
            p.chest = rest.chest.lerp(v(-0.18, 1.5, 0.16), k);
            0.7
        }
        Action::AirDodge { .. } => {
            p = airborne(f.kind, f.vel.y);
            p.chest = v(0.34, 0.5, 0.12);
            p.feet = [v(-0.22, 0.60, 0.14), v(0.22, 0.56, 0.06)];
            p.toes = [0.8; 2];
            0.5
        }
        Action::Shield | Action::ShieldStun { .. } => {
            p.hips = v(0.0, -0.32, -0.02);
            p.chest = v(0.32, 0.0, 0.0);
            p.feet = [v(-0.29, FLAT, 0.14), v(0.29, FLAT, -0.18)];
            if matches!(f.action, Action::ShieldStun { .. }) {
                p.hips.z = -0.16;
                p.chest.x = 0.10;
            }
            0.6
        }
        // Butts right into the blow.
        Action::Parry => {
            p.hips = v(0.0, -0.18, 0.18);
            p.chest = v(0.46, 0.0, 0.0);
            p.feet = [v(-0.27, FLAT, 0.32), v(0.27, FLAT, -0.30)];
            0.9
        }
        Action::Dizzy => {
            p.hips = v((t * 2.3).sine() * 0.10, -0.20, (t * 3.0).cosine() * 0.05);
            p.chest = v(0.16 + (t * 3.0).sine() * 0.16, 0.0, (t * 2.3).sine() * 0.24);
            0.2
        }
        Action::Hurt { frames, tumble } if f.grounded || !tumble => {
            // Rocked hard, one foot off the floor, and it settles as the stun runs out.
            let k = if flat(f.knock).dot(f.facing) > 0.02 { -1.0 } else { 1.0 };
            let hard = 1.0 - 0.7 * smooth(frame / (frames as f32).max(1.0) - 0.35, 0.65);
            let mut q = if f.grounded { rest } else { airborne(f.kind, f.vel.y) };
            let base = q;
            q.chest = v(-0.62 * k, 0.26, 0.16);
            if f.grounded {
                q.hips = v(0.0, -0.16, -0.16 * k);
                q.feet = [v(-0.26, 0.32, 0.30 * k), v(0.27, FLAT, -0.20 * k)];
                q.toes = [-0.2, 0.0];
            } else {
                q.feet = [v(-0.24, 0.40, 0.44 * k), v(0.25, 0.28, 0.18 * k)];
                q.toes = [0.2, 0.6];
            }
            p = base.lerp(&q, hard);
            0.65
        }
        Action::Down if f.grounded => {
            // On its back like a beetle, feet still going.
            p.lean.x = -1.5;
            p.hips = v(0.0, -0.50, 0.0);
            p.chest = Vec3::ZERO;
            let kick = (t * 9.0).sine() * 0.05;
            p.feet = [v(-0.22, 0.34 + kick, 0.26), v(0.22, 0.30 - kick, 0.18)];
            p.toes = [0.7; 2];
            0.3
        }
        Action::GetUp { .. } => {
            // Rocks forward onto its feet, and up.
            let over = smooth(frame, 11.0);
            p = sunk(&rest, 0.45).lerp(&rest, smooth(frame - 12.0, 13.0));
            p.lean.x = -1.5 * (1.0 - over);
            p.chest.x *= over;
            0.7
        }
        _ => return None,
    };
    Some(Goal {
        pose: p,
        rate,
        spin: Vec3::ZERO,
    })
}
