//! How the round one moves. It is a ball with short arms and legs that go back into it when it curls up,
//! and it is told what to do by remote. What it does on its feet it does like the third, in its own size
//! ([`round`]). Everything else is here: rolling, and the attacks that are the whole ball.

use crate::data::{MoveData, Throw, U};
use crate::fighter::flat;
use crate::num::Trig;
use crate::pose::{Blow, Goal, Manner, Pose, smooth, stance};
use crate::{Action, Fighter, Kind, Move, Vec3};
use std::f32::consts::{PI, TAU};

/// How big the ball is, how high its middle is when it stands, and how high its hips are.
pub const R: f32 = 0.5;
const MIDDLE: f32 = 0.78;
const HIP: f32 = 0.46;
/// Its legs and arms next to the third's.
const LEG: f32 = 0.42;
const ARM: f32 = 0.74;
/// The length of its steps next to the third's.
pub const STEP: f32 = LEG * 1.15;
/// The remote reaches this far past the stage, and gets weaker over the last few metres.
const RANGE: f32 = 7.0;
const FADES: f32 = 3.0;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Its jumps in the air, one after the other: how fast up, in Melee units, and the energy each takes.
pub const JUMPS: [(f32, f32); 5] = [(2.8, 0.0), (2.45, 0.0), (2.35, 4.0), (2.25, 4.0), (2.15, 4.0)];

/// The wormhole opens on this frame, and stays open while the button is held, but at least and at most so long.
pub const OPENS: u16 = 10;
pub const OPEN: (u16, u16) = (16, 80);
/// How far away it pulls, how close it has to be to swallow, and how fast it draws at its edge and in the middle.
pub const DRAWS: f32 = 4.6;
pub const SWALLOWS: f32 = 0.75;
const DRAFT: (f32, f32) = (0.3, 1.75);

/// Frames of the way up, of turning over at the top, and of the drop.
pub const TOP: u16 = 26;
pub const DROPS: u16 = 32;
/// It stays on this one until there is a floor.
pub const DROPPING: u16 = 36;

/// Where the wormhole is while it is open.
pub fn mouth(f: &Fighter) -> Option<Vec3> {
    let open = f.kind == Kind::Ball && f.charge > 0 && f.frame < OPENS + 2;
    (open && matches!(f.action, Action::Attack { m: Move::Bolt, .. })).then(|| f.local(v(0.0, 0.85, 1.0), f.pos))
}

/// How a wormhole at `mouth` moves somebody on this frame.
pub fn draft(mouth: Vec3, f: &Fighter) -> Vec3 {
    let mut to = mouth - f.centre();
    if f.grounded {
        to.y = 0.0;
    }
    let far = to.length();
    let near = 1.0 - far / DRAWS;
    if near <= 0.0 {
        return Vec3::ZERO;
    }
    let pull = (DRAFT.0 + (DRAFT.1 - DRAFT.0) * near * near) * U;
    // A shield digs in.
    let pull = if f.shielding() { pull * 0.5 } else { pull };
    to.normalize_or_zero() * pull.min(far)
}

/// How well the remote gets through, from 1 to 0. Without it there are no specials but the way back.
pub fn signal(f: &Fighter) -> f32 {
    if f.arena.walled {
        return 1.0;
    }
    let out = (flat(f.pos).length() - f.arena.radius).max(0.0);
    let off = (out * out + f.pos.y * f.pos.y).sqrt();
    ((RANGE - off) / FADES).clamp(0.0, 1.0)
}

/// On the ground it only walks on its feet.
pub fn rolls(f: &Fighter) -> bool {
    matches!(f.action, Action::Dash | Action::Run | Action::Roll { .. } | Action::RunTurn { .. })
        || matches!(f.action, Action::Tech { dir } if dir != glam::Vec2::ZERO)
        || matches!(
            f.action,
            Action::Attack {
                m: Move::Rush | Move::Discharge,
                ..
            }
        )
}

/// How far the ball turns on this frame: over the ground as far as it goes, in the air as the move wants.
pub fn turning(f: &Fighter) -> f32 {
    let along = flat(f.vel).dot(f.facing);
    match f.action {
        // Spinning on the spot while it winds up.
        Action::Attack { m: Move::Discharge, .. } if f.frame <= 9 => 0.25 + f.charge as f32 * 0.012,
        Action::Attack { m: Move::Nair, .. } => 0.62,
        Action::Attack { m: Move::Rise, .. } if f.frame >= TOP => 0.8,
        Action::Attack { m: Move::Uair, .. } => -0.42,
        Action::Attack {
            m: Move::DashAttack | Move::Dair,
            ..
        } => 0.35,
        _ if rolls(f) => along / R,
        Action::Air if f.flip != 0 => 0.3 * f.flip as f32,
        _ => 0.0,
    }
}

/// The third's pose in the round one's size, with the hands outside the ball.
fn round(p: &Pose) -> Pose {
    let mut q = *p;
    q.hips = p.hips * LEG;
    q.chest = p.chest * 0.75;
    q.lean = p.lean * if p.lean.x.abs() > 1.0 { 1.0 } else { 0.7 };
    q.head = p.head * 0.5;
    for i in 0..2 {
        let side = if i == 0 { -1.0 } else { 1.0 };
        let f = p.feet[i];
        q.feet[i] = v(side * 0.07 + f.x * 0.9, 0.08 + (f.y - 0.08) * LEG, f.z * STEP);
        let h = p.hands[i];
        let mut h = v(h.x * 1.1, 1.0 + (h.y - 1.515) * ARM, h.z * ARM);
        // Around the belly, not through it.
        let from = h - v(0.0, MIDDLE + q.hips.y, 0.0);
        let least = R + 0.10;
        if from.length() < least {
            h += from.normalize_or(v(side, 0.0, 0.0)) * (least - from.length());
        }
        q.hands[i] = h;
    }
    q
}

/// Curled up and turned this far, with its middle this high. Arms, legs and head are inside.
fn curled(turn: f32, high: f32) -> (Pose, Vec3) {
    let mut p = round(&stance(Kind::Third, 0.0));
    // It turns round its hips, so they go round the middle.
    let off = MIDDLE - HIP;
    let (s, c) = turn.both();
    p.hips = v(0.0, high - off * c - HIP, -off * s);
    p.lean = Vec3::ZERO;
    p.pelvis = Vec3::ZERO;
    p.chest = Vec3::ZERO;
    p.head = Vec3::ZERO;
    p.hands = [v(-0.44, 0.86, 0.2), v(0.44, 0.86, 0.2)];
    p.feet = [v(-0.17, 0.26, 0.1), v(0.17, 0.26, 0.1)];
    p.toes = [0.0; 2];
    p.tuck = 1.0;
    (p, v(turn, 0.0, 0.0))
}

/// What to do on this frame, made from what the third would.
pub fn goal(f: &Fighter, third: Goal, manner: Manner, turn: f32) -> Goal {
    let frame = f.frame as f32;
    let base = Goal {
        pose: round(&third.pose),
        rate: third.rate,
        spin: third.spin,
    };
    // Into the ball quickly. Then everything has to stay where the floor is.
    let ball = |high: f32, start: f32| {
        let (pose, spin) = curled(turn, high);
        Goal {
            pose,
            rate: if frame < start { 0.6 } else { 1.0 },
            spin,
        }
    };
    if manner != Manner::Ready {
        return base;
    }
    match f.action {
        Action::Attack { m, .. } => match f.move_data() {
            Some((_, d)) => attack(f, m, &d, base, turn),
            None => base,
        },
        Action::Walk => base,
        // Full for a moment, and then out with it.
        Action::Throwing { t } if t.warps() => {
            let mut g = base;
            g.pose = round(&if f.grounded { stance(Kind::Third, 0.0) } else { third.pose });
            g.spin = Vec3::ZERO;
            g.rate = 0.6;
            let out = t.release() as f32;
            if frame < out - 4.0 {
                let k = smooth(frame - 2.0, 5.0);
                g.pose.body = Vec3::ONE.lerp(v(1.20, 1.12, 1.24), k);
                g.pose.hands = [v(-0.60, 0.92, 0.42), v(0.60, 0.92, 0.42)];
            } else if frame < out + 9.0 {
                g.rate = 0.9;
                g.pose.body = v(0.94, 1.0, 0.94);
                let (lean, hands) = match t {
                    Throw::WarpUp => (-0.20, v(0.34, 1.62, 0.16)),
                    Throw::WarpBack => (-0.30, v(0.78, 1.20, -0.12)),
                    _ => (0.20, v(0.26, 1.06, 0.64)),
                };
                g.pose.lean.x = lean;
                g.pose.hands = [v(-hands.x, hands.y, hands.z), hands];
            }
            g
        }
        // Its arms are as long as it needs to hang by them.
        Action::Ledge => {
            let mut g = base;
            g.pose.hips = v(0.0, 0.02, -0.22);
            g.pose.hands = [v(-0.3, 1.36, 0.34), v(0.3, 1.36, 0.34)];
            g
        }
        Action::RunTurn { to } if flat(f.vel).dot(to) <= 0.0 => {
            let mut g = ball(R - 0.05, 3.0);
            g.pose.body = v(1.05, 0.88, 1.08); // digs in, still spinning
            g
        }
        _ if rolls(f) => ball(R, 3.0),
        Action::Air if f.flip != 0 && f.frame < 20 => ball(MIDDLE, 3.0),
        Action::AirDodge { .. } => ball(MIDDLE, 4.0),
        // Knocked over, it lies on its back and its legs do not reach the floor.
        Action::Down | Action::Blackout { .. } if f.grounded => {
            let mut g = base;
            let front = matches!(f.action, Action::Blackout { .. });
            let lean = if front { 1.35f32 } else { -1.35 };
            let (s, c) = lean.both();
            g.pose.lean = v(lean, 0.0, 0.0);
            g.pose.hips = v(0.0, R - (MIDDLE - HIP) * c - HIP, -(MIDDLE - HIP) * s);
            g.pose.feet = [v(-0.2, 0.14, 0.12), v(0.22, 0.1, 0.02)];
            g.pose.hands = [v(-0.72, 0.9, 0.1), v(0.7, 0.75, 0.2)];
            g
        }
        // Long on the way up and on the way down, round at the top.
        Action::Air | Action::Helpless => {
            let mut g = base;
            let k = (f.vel.y.abs() / 0.30).min(1.0) * 0.10;
            g.pose.body = v(1.0 - k * 0.5, 1.0 + k, 1.0 - k * 0.5);
            g
        }
        // Pressed in by the hit, and round again before it can act.
        Action::Hurt { .. } if !f.grounded || f.hitlag > 0 => {
            let mut g = base;
            let k = 0.16 * (1.0 - frame / 14.0).max(0.0);
            g.pose.body = v(1.0 + k * 0.6, 1.0 + k * 0.6, 1.0 - k);
            g
        }
        _ => base,
    }
}

/// A foot given for where it really is, in a pose that leans this far.
fn upright(foot: Vec3, lean: f32) -> Vec3 {
    let (s, c) = lean.both();
    let y = foot.y - HIP;
    v(foot.x, HIP + y * c + foot.z * s, foot.z * c - y * s)
}

/// What it does with its short arms and legs. The belly goes along with all of it, or nobody would see them.
fn limbs(m: Move, base: &Pose, rest: &Pose) -> Option<Blow> {
    use Move::*;
    let (mut coil, mut hit) = (*base, *base);
    let mut low = *rest;
    low.hips.y -= 0.05;
    low.body = v(1.05, 0.92, 1.05);
    let stands = [v(-0.21, 0.08, 0.14), v(0.23, 0.08, -0.16)];
    let lean = |p: &mut Pose, by: f32, feet: [Vec3; 2]| {
        p.lean.x = by;
        p.feet = feet.map(|q| upright(q, by));
        p.toes = [-by; 2];
    };
    match m {
        Jab1 | Jab2 => {
            let (i, side) = if m == Jab1 { (0, 1.0) } else { (1, -1.0) };
            coil.hips.z = -0.07;
            coil.chest = v(-0.04, side * -0.55, 0.0);
            coil.hands[i] = v(side * -0.70, 0.86, -0.02);
            lean(&mut coil, -0.08, stands);
            hit.hips.z = -0.02;
            hit.chest = v(0.08, side * 0.60, 0.0);
            hit.hands[i] = v(side * -0.24, 1.07, if i == 0 { 0.56 } else { 0.62 });
            hit.hands[1 - i] = v(side * 0.66, 0.86, 0.02);
            hit.body = v(0.98, 0.98, 1.05);
            lean(&mut hit, 0.14, stands);
        }
        // Both palms, and the belly behind them.
        Jab3 => {
            coil.hips = v(0.0, -0.05, -0.13);
            coil.chest = Vec3::ZERO;
            coil.hands = [v(-0.64, 0.88, 0.04), v(0.64, 0.88, 0.04)];
            coil.body = v(1.02, 0.97, 0.90);
            lean(&mut coil, -0.16, stands);
            hit.hips = v(0.0, -0.02, 0.0);
            hit.chest = Vec3::ZERO;
            hit.hands = [v(-0.26, 1.0, 0.60), v(0.26, 1.0, 0.60)];
            hit.body = v(1.0, 0.97, 1.12);
            lean(&mut hit, 0.18, stands);
        }
        // Falls back on one leg and throws the other up, arms wide.
        ForwardTilt => {
            coil.hips = v(-0.04, -0.07, -0.02);
            coil.hands = [v(-0.60, 0.98, 0.30), v(0.62, 0.92, 0.24)];
            lean(&mut coil, 0.26, [v(-0.12, 0.08, 0.04), v(0.20, 0.22, -0.26)]);
            coil.toes[1] = 0.5;
            hit.hips = v(-0.05, 0.0, 0.02);
            hit.chest = v(0.0, -0.2, 0.0);
            hit.hands = [v(-0.74, 0.96, 0.10), v(0.76, 0.92, 0.02)];
            hit.body = v(0.98, 0.98, 1.04);
            lean(&mut hit, -0.50, [v(-0.12, 0.08, 0.04), v(0.10, 0.56, 0.42)]);
            hit.toes[1] = 0.1;
        }
        // The belly forward and down, one leg straight out behind.
        Bair => {
            coil.chest = v(0.0, -0.3, 0.0);
            coil.hands = [v(-0.56, 0.86, 0.36), v(0.56, 0.84, 0.36)];
            coil.body = v(1.03, 1.03, 0.90);
            lean(&mut coil, -0.30, [v(-0.15, 0.24, 0.22), v(0.16, 0.20, 0.16)]);
            hit.chest = v(0.0, 0.2, 0.0);
            hit.hands = [v(-0.66, 1.04, 0.30), v(0.66, 1.00, 0.26)];
            hit.body = v(0.95, 0.95, 1.10);
            lean(&mut hit, 0.80, [v(-0.12, 0.58, -0.40), v(0.17, 0.20, 0.10)]);
            hit.toes = [1.2, 0.0];
        }
        _ => return None,
    }
    let past = hit.lerp(base, 0.35);
    if m == Bair {
        low = *base;
    }
    Some(Blow { coil, hit, past, low })
}

fn attack(f: &Fighter, m: Move, d: &MoveData, base: Goal, turn: f32) -> Goal {
    use Move::*;
    let frame = f.frame as f32;
    let first = d.hits.first().map_or(12, |h| h.frames.0) as f32;
    let last = d.hits.iter().map(|h| h.frames.1).max().unwrap_or(18) as f32;
    let end = d.iasa as f32;
    let still = if f.grounded { stance(Kind::Third, 0.0) } else { base.pose };
    let rest = if f.grounded { round(&still) } else { base.pose };
    let ball = |high: f32, start: f32| {
        let (pose, spin) = curled(turn, high);
        Goal {
            pose,
            rate: if frame < start { 0.6 } else { 1.0 },
            spin,
        }
    };
    let open = |rate: f32| Goal {
        pose: rest,
        rate,
        spin: Vec3::ZERO,
    };
    if let Some(b) = limbs(m, &rest, &round(&stance(Kind::Third, 0.0))) {
        let mut pose = b.at(&rest, frame, (first, last, end));
        if matches!(m, Bair | ForwardTilt) && (first - 2.0..first).contains(&frame) {
            let side = usize::from(m == ForwardTilt);
            let k = if frame == first - 2.0 { 0.32 } else { 0.8 };
            pose.feet[side] = b.coil.feet[side].lerp(b.hit.feet[side], k);
        }
        return Goal {
            pose,
            rate: if frame < first - 1.0 { 0.85 } else { 1.0 },
            spin: Vec3::ZERO,
        };
    }
    match m {
        // The whole ball, for as long as it can hit.
        Nair | Uair if frame <= last + 2.0 => ball(MIDDLE, 3.0),
        // Pulls the hole open between its hands, and leans away from it so as not to go in itself.
        Bolt if frame < OPENS as f32 + 6.0 => {
            let mut g = open(0.55);
            let open = f.charge > 0;
            let shake = (f.charge as f32 * 1.9).sine() * 0.014;
            g.pose.lean.x = if open { -0.24 } else { 0.10 };
            g.pose.hips = v(shake, -0.06, if open { -0.10 } else { 0.0 });
            g.pose.hands = if open {
                [v(-0.62, 1.12 + shake, 0.46), v(0.62, 0.70 - shake, 0.46)]
            } else {
                [v(-0.20, 0.92, 0.62), v(0.20, 0.84, 0.62)]
            };
            g.pose.body = if open { v(1.05, 1.0, 0.92) } else { v(0.96, 0.96, 1.04) };
            if f.grounded {
                g.pose.feet = [v(-0.24, 0.08, 0.20), v(0.26, 0.08, -0.22)];
            }
            g
        }
        Rush if frame <= last + 2.0 => ball(R, 4.0),
        Discharge if frame <= last + 2.0 => {
            let mut g = ball(R, 4.0);
            if frame <= 9.0 {
                // Presses itself into the floor while it winds up.
                let k = (f.charge as f32 / 50.0).min(1.0);
                g.pose.body = v(1.0 + 0.08 * k, 0.92 - 0.12 * k, 1.0 + 0.10 * k);
            }
            g
        }
        Rise if frame < 6.0 => {
            let mut g = open(0.7);
            g.pose.hips.y = -0.16;
            g.pose.body = v(1.12, 0.78, 1.12);
            g
        }
        // Up with both hands first, then into the ball, and down with all of it.
        Rise if frame < TOP as f32 => {
            let mut g = open(0.7);
            g.pose.lean.x = 0.0;
            g.pose.hands = [v(-0.26, 1.66, 0.12), v(0.26, 1.66, 0.12)];
            g.pose.feet = [v(-0.12, 0.10, -0.10), v(0.12, 0.02, -0.04)];
            g.pose.toes = [0.8; 2];
            let k = 1.0 - smooth(frame - 8.0, 16.0);
            g.pose.body = v(1.0 - 0.12 * k, 1.0 + 0.24 * k, 1.0 - 0.12 * k);
            g
        }
        Rise if frame <= DROPPING as f32 => {
            let mut g = ball(MIDDLE, TOP as f32 + 4.0);
            g.pose.body = if frame < DROPS as f32 {
                Vec3::splat(0.92)
            } else {
                v(0.92, 1.16, 0.92)
            };
            g
        }
        // Thrown at them back first, and it bounces back onto its feet.
        DashAttack if frame <= last => {
            let mut g = ball(R + 0.10 * (smooth(frame - 2.0, 5.0) - smooth(frame - 8.0, 6.0)), 3.0);
            if (first..first + 4.0).contains(&frame) {
                g.pose.body = v(1.10, 0.90, 1.16);
            }
            g
        }
        // Sits down on whoever is under it.
        Dair if frame <= last => {
            let mut g = ball(MIDDLE, 4.0);
            if frame >= first {
                g.pose.body = v(0.90, 1.16, 0.90);
            }
            g
        }
        // A drill: laid out flat, head first, turning about its own length.
        Fair if frame <= last + 1.0 => {
            let mut g = open(0.5);
            g.pose.tuck = 0.55;
            g.pose.lean = v(1.25, 0.0, 0.0);
            g.pose.hands = [v(-0.30, 1.30, 0.1), v(0.30, 1.30, 0.1)];
            g.pose.feet = [v(-0.12, 0.14, -0.05), v(0.12, 0.14, -0.05)];
            g.pose.toes = [1.2; 2];
            g.pose.chest.y = ((frame - first) * 0.9).sine() * 1.4;
            g.pose.body = v(0.94, 0.94, 1.12);
            g
        }
        // Winds its belly back, then swells up and lets them have all of it.
        ForwardSmash => {
            let mut g = open(0.55);
            if frame < first - 1.0 {
                let shake = (f.charge as f32 * 2.1).sine() * 0.012 * (f.charge as f32 / 20.0).min(1.5);
                let wind = smooth(frame, 4.0);
                g.pose.lean.x = 0.22 * wind;
                g.pose.hips = rest.hips.lerp(v(shake, -0.10, -0.16), wind);
                g.pose.body = Vec3::ONE.lerp(v(0.92, 0.94, 0.86), wind);
                g.pose.hands = [v(-0.66, 0.92, -0.18), v(0.66, 0.92, -0.18)];
                if frame == first - 2.0 {
                    g.pose.hips = v(0.0, -0.06, 0.05);
                    g.pose.lean.x = -0.04;
                }
            } else if frame <= last + 3.0 {
                g.rate = 0.85;
                g.pose.lean.x = -0.30;
                g.pose.hips = v(0.0, -0.02, 0.22);
                g.pose.body = v(1.26, 1.20, 1.36);
                g.pose.hands = [v(-0.72, 1.05, -0.22), v(0.72, 1.05, -0.22)];
                g.pose.feet = [v(-0.22, 0.08, 0.16), v(0.24, 0.10, -0.24)];
            } else {
                // Goes down again like a spring.
                let k = ((frame - last - 3.0) / (end - last - 3.0)).clamp(0.0, 1.0);
                let ring = (k * TAU * 1.5).cosine() * (1.0 - k) * 0.10;
                g.pose.body = v(1.0 + ring, 1.0 - ring, 1.0 + ring);
                g.rate = 0.6;
            }
            g
        }
        // Down flat, and up like a cork.
        UpSmash | UpTilt => {
            let big = if m == UpSmash { 1.0 } else { 0.6 };
            let mut g = open(0.6);
            if frame < first - 1.0 {
                g.pose.hips.y = -0.16;
                g.pose.body = Vec3::ONE.lerp(v(1.22, 0.70, 1.22), big);
            } else if frame <= last + 1.0 {
                g.rate = 0.9;
                g.pose.hips.y = 0.04;
                g.pose.body = Vec3::ONE.lerp(v(0.84, 1.46, 0.84), big);
                g.pose.toes = [0.7; 2];
            }
            if frame >= first - 1.0 {
                let back = smooth(frame - last - 1.0, 5.0);
                g.pose.hands = [v(-0.34, 1.5, 0.05), v(0.34, 1.5, 0.05)];
                for (hand, home) in g.pose.hands.iter_mut().zip(rest.hands) {
                    *hand = hand.lerp(home, back);
                }
            }
            g
        }
        // Round like a top, arms out.
        DownSmash | DownTilt => {
            let mut g = open(0.6);
            let k = smooth(frame - first + 3.0, last - first + 6.0);
            g.spin.y = k * TAU * if m == DownTilt { 1.0 } else { 2.0 };
            g.pose.hips.y = -0.10;
            let up = if m == DownTilt { 0.34 } else { 0.72 };
            g.pose.hands = [v(-0.92, up, 0.0), v(0.92, up, 0.0)];
            // On the tips of its toes, close together, or they would go round in a circle.
            g.pose.feet = [v(-0.07, 0.12, -0.05), v(0.07, 0.12, -0.05)];
            g.pose.toes = [0.6; 2];
            g.pose.body = v(1.06, 0.92, 1.06);
            if frame > last + 3.0 {
                g = open(0.3);
            }
            g
        }
        Bolt | Rush | Rise | Discharge | Nair | Uair | Dair | DashAttack | Fair => open(0.35),
        _ => base,
    }
}

/// Out of the ball, there is less than half a turn to undo.
pub fn unwind(spin: Vec3) -> Vec3 {
    let left = (spin.x + PI).rem_euclid(TAU) - PI;
    v(if left.abs() < 0.05 { 0.0 } else { left * 0.62 }, spin.y, 0.0)
}
