//! Animations made in Blender, for whatever has one: `art/moves/third.blend`, baked by `art/moves.py` into
//! `data/third.clips`. The rest is posed by `pose.rs`.
//!
//! A clip has the turn of every bone, and the same moment as a `Pose`. The turns are what the bones do. The pose
//! places the hips and feet, so feet are kept on the floor the same way for both, and one goes over into the other.

use crate::fighter::flat;
use crate::num::Trig;
use crate::pose::{Manner, Pose, accent, smooth, stance};
use crate::skeleton::{Bone, Role, model, tilt};
use crate::{Action, Fighter, Kind, Move};
use glam::{Quat, Vec3};
use serde::Serialize;
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// How many bones a clip turns.
pub const TURNED: usize = 18;

/// Feet are the last two.
pub const FEET: usize = 16;

/// How each bone is turned against the one it hangs on, but feet against the ground.
pub type Turns = [Quat; TURNED];

/// Which of them a bone is. The knee follows from thigh and foot.
pub fn index(r: Role) -> Option<usize> {
    Some(match r {
        Role::Pelvis => 0,
        // The three of the spine and the two of the neck are told apart by their share.
        Role::Spine(s) if s < 0.3 => 1,
        Role::Spine(s) if s < 0.38 => 2,
        Role::Spine(s) if s < 0.5 => 3,
        Role::Head(s) if s < 0.5 => 4,
        Role::Head(_) => 5,
        Role::Shoulder(s) => 6 + s,
        Role::Upper(s) => 8 + s,
        Role::Fore(s) => 10 + s,
        Role::Hand(s) => 12 + s,
        Role::Thigh(s) => 14 + s,
        Role::Foot(s) => FEET + s,
        _ => return None,
    })
}

struct Clip {
    name: String,
    /// Goes round and round.
    round: bool,
    frames: Vec<(Turns, Pose)>,
}

static THIRD: LazyLock<Vec<Clip>> = LazyLock::new(|| read(include_bytes!("../data/third.clips")));

fn read(data: &[u8]) -> Vec<Clip> {
    let (bones, hips) = crate::data::skeleton(Kind::Third);
    let pivot = hips - bones[Bone::Pelvis as usize].pos;
    let forearms = [Bone::LowerArmL, Bone::LowerArmR].map(|b| bones[b as usize].dir);
    let mut at = 0;
    let mut take = |n: usize| {
        at += n;
        &data[at - n..at]
    };
    assert_eq!(take(8), b"DLCLIPS1");
    let two = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let count = two(take(2));
    (0..count)
        .map(|_| {
            let long = take(1)[0] as usize;
            let name = String::from_utf8_lossy(take(long)).into_owned();
            let round = take(1)[0] != 0;
            let frames = two(take(2));
            let mut number = |scale: f32| two(take(2)) as i16 as f32 / scale;
            let mut frames: Vec<_> = (0..frames)
                .map(|_| {
                    let mut turns: Turns = std::array::from_fn(|_| Quat::from_array(std::array::from_fn(|_| number(32767.0))).normalize());
                    for (hand, axis) in turns[12..14].iter_mut().zip(forearms) {
                        let bend = Quat::from_rotation_arc(axis, *hand * axis);
                        let twist = bend.inverse() * *hand;
                        *hand = Quat::IDENTITY.rotate_towards(bend, 1.13) * Quat::IDENTITY.rotate_towards(twist, 1.75);
                    }
                    let mut v = || Vec3::from_array(std::array::from_fn(|_| number(8192.0)));
                    let mut p = stance(Kind::Third, 0.0);
                    (p.pelvis, p.chest, p.head, p.hips) = (v(), v(), v(), v());
                    (p.hands, p.feet) = ([v(), v()], [v(), v()]);
                    p.toes = [number(8192.0), number(8192.0)];
                    (turns, p)
                })
                .collect();
            let counter = match name.as_str() {
                "ForwardTilt" => Some(0.0),
                "Tech" | "TechAhead" | "TechBack" | "RollAhead" | "RollBack" => Some(0.25),
                "GetUp" | "JumpAhead" => Some(1.0),
                _ => None,
            };
            if let Some(counter) = counter {
                for (turns, pose) in &mut frames {
                    let high = [Bone::ThighL, Bone::ThighR]
                        .into_iter()
                        .enumerate()
                        .map(|(i, b)| (turns[14 + i] * bones[b as usize].dir).y)
                        .fold(0.0, f32::max);
                    if high > 0.0 {
                        let back = Quat::from_rotation_x(libm::asinf(high.min(1.0)));
                        pose.hips += model(turns[0] * (pivot - back * pivot));
                        turns[0] *= back;
                        turns[14] = back.inverse() * turns[14];
                        turns[15] = back.inverse() * turns[15];
                        turns[1] = Quat::IDENTITY.slerp(back.inverse(), counter) * turns[1];
                    }
                }
            }
            for i in (1..frames.len()).rev() {
                let next = frames[i].0;
                let turns = &mut frames[i - 1].0;
                for side in 0..2 {
                    let upper = |q: &Turns| q[6 + side] * q[8 + side];
                    let fore = |q: &Turns| upper(q) * q[10 + side];
                    let dot = upper(turns)
                        .dot(upper(&next))
                        .abs()
                        .min(fore(turns).dot(fore(&next)).abs())
                        .min(turns[10 + side].dot(next[10 + side]).abs());
                    if dot < 0.83 {
                        let k = 1.0 - 0.54 / libm::acosf(dot);
                        for j in [6, 8, 10, 12] {
                            turns[j + side] = turns[j + side].slerp(next[j + side], k);
                        }
                    }
                }
            }
            Clip { name, round, frames }
        })
        .collect()
}

fn mix(a: &Turns, b: &Turns, k: f32) -> Turns {
    std::array::from_fn(|i| a[i].slerp(b[i], k))
}

/// What a clip does at some frame, and which one it is.
struct Shown {
    id: u8,
    turns: Turns,
    pose: Pose,
    /// Frames to get into it.
    into: u8,
}

fn at(name: &str, frame: f32, into: u8) -> Option<Shown> {
    let frame = frame.max(0.0);
    let id = THIRD.iter().position(|c| c.name == name);
    debug_assert!(id.is_some(), "no clip {name}: export it with art/moves.py");
    let id = id?;
    let c = &THIRD[id];
    let n = c.frames.len();
    let (i, k) = (frame as usize, frame.fract());
    let (a, b) = if c.round {
        (i % n, (i + 1) % n)
    } else {
        (i.min(n - 1), (i + 1).min(n - 1))
    };
    let (a, b) = (&c.frames[a], &c.frames[b]);
    let (turns, pose) = if k == 0.0 { *a } else { (mix(&a.0, &b.0, k), a.1.lerp(&b.1, k)) };
    Some(Shown {
        id: id as u8 + 1,
        turns,
        pose,
        into,
    })
}

/// The short guard loop sits over a slower transfer of weight. The hands settle after the shoulders.
fn idle(time: u32) -> Option<Shown> {
    let mut s = at("Idle", (time % u32::from(IDLE)) as f32, 6)?;
    let t = time as f32 / 60.0;
    let beat = t % 4.8;
    let load = accent(beat - 0.36, 0.46, 0.16, 0.34);
    let shift = accent(beat - 1.06, 0.32, 0.56, 0.68) - load;
    let guard = accent(t % 9.6 - 0.58, 0.27, 0.23, 0.48);
    let glance = accent(t % 12.0 - 3.15, 0.32, 0.28, 0.46);
    let breath = (t * 2.1).sine();
    s.pose.hips += Vec3::new(-0.028 * shift, 0.012 * breath - 0.036 * load, 0.063 * shift);
    let lean = 0.062 * shift - 0.028 * breath;
    s.turns[3] *= tilt(Vec3::new(lean, 0.08 * shift, -0.04 * shift));
    s.turns[5] *= tilt(Vec3::new(
        -lean - 0.055 + 0.16 * glance,
        -0.08 * shift - 0.21 * glance,
        0.04 * shift,
    ));

    let bones = crate::data::skeleton(Kind::Third).0;
    let lift = accent(t % 12.0 - 3.26, 0.36, 0.41, 0.65);
    s.turns[8] *= tilt(Vec3::X * (-0.09 * shift - 0.28 * guard));
    s.turns[10] = Quat::from_axis_angle(bones[Bone::UpperArmL as usize].hinge, 0.12 * shift - 0.39 * guard) * s.turns[10];
    s.turns[9] *= tilt(Vec3::X * (-0.13 - 0.24 * lift));
    s.turns[11] = Quat::from_axis_angle(bones[Bone::UpperArmR as usize].hinge, -0.18 - 0.18 * lift) * s.turns[11];
    s.pose.fist = 1.0 - 0.64 * accent(t % 12.0 - 3.53, 0.18, 0.23, 0.22);
    Some(s)
}

/// The clip for what somebody is doing, if there is one.
fn shown(f: &Fighter, manner: Manner, phase: f32, time: u32) -> Option<Shown> {
    if f.kind == Kind::Third && f.action == Action::Idle && f.grounded {
        // Slow ones: so many ticks for each of their frames, and how far the hands are closed.
        let slow = match manner {
            Manner::Calm => Some(("Stand", 7, 0.32)),
            Manner::Talk => Some(("Talk", 5, 0.22)),
            Manner::Ponder => Some(("Ponder", 6, 0.55)),
            Manner::Kneel => Some(("Kneel", 6, 0.40)),
            Manner::Listen => Some(("Listen", 6, 0.32)),
            Manner::Gaze => Some(("Gaze", 5, 0.25)),
            _ => None,
        };
        if let Some((name, ticks, fist)) = slow {
            let mut s = at(name, (time % (SLOW * ticks)) as f32 / ticks as f32, 16)?;
            s.pose.fist = fist;
            if manner == Manner::Calm {
                let t = time as f32 / 60.0;
                let breath = (t * 1.8).sine();
                let shift = accent(t % 8.4 - 0.6, 1.1, 2.3, 1.4) - accent(t % 8.4 - 5.4, 0.9, 0.5, 1.2);
                let glance = accent(t % 6.7 - 1.8, 0.25, 0.85, 0.53);
                s.pose.hips += Vec3::new(0.024 * shift, 0.008 * breath, 0.017 * shift);
                s.turns[3] *= tilt(Vec3::new(-0.032 * breath, 0.046 * shift, 0.03 * shift));
                s.turns[5] *= tilt(Vec3::new(
                    0.025 * breath + 0.06 * glance,
                    0.21 * glance - 0.06 * shift,
                    -0.03 * shift,
                ));
                s.turns[8] *= tilt(Vec3::X * (0.045 * shift));
                s.turns[9] *= tilt(Vec3::X * (-0.045 * shift));
            }
            return Some(s);
        }
    }
    let speed = flat(f.vel).length() * 60.0;
    let own = match manner {
        Manner::Ready => true,
        // Nobody about: he stands and walks with his arms down, but runs and jumps as ever.
        Manner::Calm => match f.action {
            Action::Dash | Action::Run | Action::RunTurn { .. } => speed > crate::pose::JOG.0,
            Action::JumpSquat { .. } | Action::Air | Action::Land { .. } | Action::Ledge | Action::Climb { .. } => true,
            _ => false,
        },
        _ => false,
    };
    if f.kind != Kind::Third || !own {
        return None;
    }
    let frame = f.frame as f32;
    let left = (phase / TAU).rem_euclid(1.0);
    match f.action {
        Action::Attack { m, .. } => {
            // Those that can be done on the ground and off it have two of them, for the legs.
            let name = match (m, f.grounded) {
                (Move::Bolt, false) => "BoltAir".into(),
                (Move::Discharge, false) => "DischargeAir".into(),
                _ => format!("{m:?}"),
            };
            let d = f.move_data()?.1;
            let first = d.hits.iter().map(|h| h.frames.0).min().unwrap_or(12);
            let last = d.hits.iter().map(|h| h.frames.1).max().unwrap_or(26);
            // Out of the stance before it, but there long before it hits.
            let mut s = at(&name, frame, if first > 9 { 4 } else { first.min(5).div_ceil(2) as u8 })?;
            if m == Move::Bair && f.frame < first {
                s.pose.feet[0] -= Vec3::new(0.0, 0.16, 0.10);
            }
            if f.frame < first
                && first - f.frame <= 2
                && let Some(next) = THIRD[s.id as usize - 1].frames.get(first as usize)
            {
                let close = f.frame + 1 == first;
                if close {
                    s.turns[0] = s.turns[0].slerp(next.0[0], 0.54);
                    s.pose.hips = s.pose.hips.lerp(next.1.hips, 0.4);
                }
                for side in 0..2 {
                    let foot = [Bone::FootL, Bone::FootR][side];
                    let kick = d.hits.iter().any(|h| h.live(first) && (h.a.bone() == foot || h.b.bone() == foot));
                    if close {
                        s.turns[14 + side] = s.turns[14 + side].slerp(next.0[14 + side], 0.54);
                    }
                    if kick || close && next.1.feet[side].y > 0.2 {
                        let k = if !close {
                            0.34
                        } else if kick {
                            0.84
                        } else {
                            0.62
                        };
                        s.pose.feet[side] = s.pose.feet[side].lerp(next.1.feet[side], k);
                    }
                }
            }
            let live = (first..=last).contains(&f.frame);
            // Held back, he shakes with it.
            if f.charge > 0 && f.frame < first {
                s.pose.hips.x += (f.charge as f32 * 2.1).sine() * 0.010 * (1.0 + f.charge as f32 / 40.0);
            }
            let impact = accent(frame - first as f32 + 2.0, 2.0, (last - first) as f32, 5.0);
            match m {
                Move::Jab3 | Move::Fair | Move::Bolt | Move::Discharge | Move::SkySpin | Move::UpTilt => {
                    s.pose.fist = 1.0 - 0.9 * accent(frame - first as f32 + 4.0, 2.0, (last - first) as f32 + 4.0, 6.0);
                }
                Move::ForwardSmash => s.pose.fists[1] += 0.4 * impact,
                Move::UpSmash => s.pose.fists[1] += 0.35 * impact,
                Move::DashAttack => {
                    let (at, grip) = d.plant.unwrap_or((6, 1.0));
                    s.pose.feet[0].z += crate::pose::braced(f, grip) * smooth(frame - at as f32 + 3.0, 3.0);
                    s.pose.fists[1] += 0.25 * accent(frame - first as f32 + 2.0, 2.0, 3.0, 4.0);
                }
                Move::Rush | Move::SkyLance if live => s.pose.body = Vec3::new(0.94, 0.94, 1.1),
                Move::Rise => {
                    // Tips along the way it goes, and is drawn out by it until it bursts.
                    let (along, side) = (flat(f.vel).dot(f.facing), flat(f.vel).dot(f.right()));
                    s.pose.lean = Vec3::new((along * 1.6).clamp(-0.7, 0.7), 0.0, (side * 1.6).clamp(-0.7, 0.7));
                    if (4..17).contains(&f.frame) {
                        s.pose.body = Vec3::new(0.93, 1.14, 0.93);
                    }
                }
                _ => (),
            }
            Some(s)
        }
        // He turns round at the end of one ahead. From there both ways are the same.
        Action::Roll { dir } => at(if dir.dot(f.facing) > 0.0 { "RollAhead" } else { "RollBack" }, frame, 2),
        Action::Tech { dir } => {
            let name = match dir.dot(f.facing) {
                0.0 => "Tech",
                d if d > 0.0 => "TechAhead",
                _ => "TechBack",
            };
            at(name, frame, 3)
        }
        Action::Shield => at("Shield", 0.0, 3),
        Action::ShieldStun { .. } => at("ShieldStun", 0.0, 2),
        Action::Lower => at("Lower", frame, 2),
        Action::Parry => at("Parry", 0.0, 2),
        Action::SpotDodge => at("SpotDodge", frame, 2),
        Action::AirDodge { .. } => at("AirDodge", frame, 3),
        Action::Helpless => at("Helpless", 0.0, 8),
        Action::Grab => {
            let mut s = at(if f.grounded { "Grab" } else { "GrabAir" }, frame, 2)?;
            s.pose.fist = 0.2;
            Some(s)
        }
        Action::Holding { .. } => at(if f.grounded { "Holding" } else { "HoldingAir" }, 0.0, 4),
        Action::Throwing { t } => {
            use crate::data::Throw::*;
            let name = match (t, f.grounded) {
                (Forward | Back, true) => "ThrowOut",
                (Up, true) => "ThrowUp",
                (Down, true) => "ThrowDown",
                (Forward | Back | AirSide | WarpAhead | WarpBack, _) => "ThrowOutAir",
                (Up | AirUp | WarpUp, _) => "ThrowUpAir",
                (Down | AirDown, _) => "ThrowDownAir",
            };
            at(name, frame, 2)
        }
        Action::Held => at("Held", 0.0, 4),
        Action::Down if f.grounded => at("Down", 0.0, 5),
        Action::Blackout { .. } if f.grounded => at("Faint", 0.0, 12),
        Action::GetUp { .. } => at("GetUp", frame, 3),
        Action::Ledge => at("Ledge", 0.0, 4),
        Action::Climb { .. } => at("Climb", frame, 2),
        Action::Idle => idle(time),
        Action::Dizzy if f.grounded => at("Dizzy", (f.frame % IDLE) as f32, 7),
        Action::Fly => {
            // Upright when he hovers, laid out flat at speed.
            let (along, side) = (flat(f.vel).dot(f.facing) / 0.234, flat(f.vel).dot(f.right()) / 0.234);
            let fast = along.clamp(-0.4, 1.0);
            let mut s = at(if fast > 0.45 { "Soar" } else { "Hover" }, (f.frame % IDLE) as f32, 9)?;
            s.pose.lean = Vec3::new(fast * 1.2, 0.0, side * 0.5);
            s.pose.fist = 0.3;
            Some(s)
        }
        Action::Crouch => at("Crouch", (f.frame % IDLE) as f32, 4),
        Action::Walk => {
            let mut s = at("Walk", left * RUN, 6)?;
            crate::pose::stepping(&mut s.pose, speed, left);
            pitch_feet(&mut s, 1.0);
            Some(s)
        }
        // The slide before he pushes off the other way.
        Action::RunTurn { to } if flat(f.vel).dot(to) <= 0.0 => at("Skid", frame.min(7.0), 4),
        Action::Skid => at("Skid", frame, 4),
        Action::Dash | Action::Run | Action::RunTurn { .. } => {
            let mut s = at("Run", left * RUN, 5)?;
            s.pose.fist = 0.75;
            let before = s.pose.toes;
            crate::pose::paced(&mut s.pose, speed, left);
            if s.pose.toes != before {
                pitch_feet(&mut s, 1.0);
            }
            // Low for as long as a dash can still turn back, and up into the run from there.
            let burst = match f.action {
                Action::Dash => ((14.0 - frame) / 6.0).clamp(0.0, 1.0),
                Action::RunTurn { .. } => 0.45,
                _ => 0.0,
            };
            s.turns[0] = tilt(Vec3::X * 0.14 * burst) * s.turns[0];
            for neck in &mut s.turns[4..6] {
                *neck *= tilt(Vec3::X * -0.05 * burst);
            }
            s.pose.hips.y -= 0.10 * burst;
            Some(s)
        }
        Action::JumpSquat { .. } => at("JumpSquat", frame, 2),
        Action::Land { lag } => {
            let rise = (frame - 2.0).max(0.0) / (lag as f32 - 2.0).max(6.0);
            at("Land", frame.min(2.0) + 12.0 * rise, 2)
        }
        Action::Air => {
            let mut s = if f.fast_fall {
                at("FastFall", 0.0, 4)?
            } else if f.flip != 0 && frame < FLIP {
                at("Flip", frame, 2)?
            } else {
                let name = match f.hop {
                    _ if f.flip != 0 => "JumpUp",
                    1 => "JumpAhead",
                    -1 => "JumpBack",
                    _ => "JumpUp",
                };
                // By how fast he rises: a short hop comes in later, and nothing is ever held and waited for.
                at(name, (1.0 - f.vel.y / f.stats().full_hop) * 20.0, if frame < 8.0 { 4 } else { 8 })?
            };
            s.pose.fist = 0.6;
            Some(s)
        }
        Action::Hurt { frames, tumble } => {
            let behind = flat(f.knock).dot(f.facing) > 0.02;
            let rising = f.knock.y / f.knock.length().max(0.001);
            let k = frame / frames.max(1) as f32 * 20.0;
            let mut s = if tumble && !f.grounded {
                at(if behind { "TumbleOver" } else { "Tumble" }, k, HIT)?
            } else {
                let name = match (f.grounded, behind) {
                    (true, false) => "HurtFront",
                    (true, true) => "HurtBehind",
                    _ if rising > 0.94 => "HurtUp",
                    (false, false) => "HurtFrontAir",
                    (false, true) => "HurtBehindAir",
                };
                at(name, k, HIT)?
            };
            s.pose.fist = 0.4;
            Some(s)
        }
        _ => None,
    }
}

/// Turns the feet of a clip the way the pose has them.
fn pitch_feet(s: &mut Shown, k: f32) {
    for i in 0..2 {
        s.turns[FEET + i] = s.turns[FEET + i].slerp(tilt(Vec3::X * s.pose.toes[i]), k);
    }
}

/// Frames a second jump turns over in.
pub const FLIP: f32 = 22.0;
/// Frames to be bent by a hit: most of them in its freeze.
const HIT: u8 = 3;
/// Ticks in a breath of his guard.
const IDLE: u16 = 72;
/// Frames of the slow ones, for when nobody fights.
const SLOW: u32 = 72;
/// How many samples a stride is.
const RUN: f32 = 32.0;
/// Frames to get out of a clip into a pose, and into one that has to be there soon.
const OUT: (u8, u8) = (6, 3);

/// The clip a body is in, or has just been in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Playing {
    id: u8,
    /// Frames until it is all there, or all gone.
    left: u8,
    /// How much of the body is the clip's: 0 is the pose alone.
    pub weight: f32,
    pub turns: Turns,
}

impl Playing {
    pub const NONE: Self = Self {
        id: 0,
        left: 0,
        weight: 0.0,
        turns: [Quat::IDENTITY; TURNED],
    };

    /// Between two frames.
    pub fn between(&self, o: &Playing, k: f32) -> Playing {
        // Coming from nowhere or going there, only one of the two has turns that mean anything.
        let turns = match (self.weight > 0.0, o.weight > 0.0) {
            (true, true) => mix(&self.turns, &o.turns, k),
            (true, false) => self.turns,
            _ => o.turns,
        };
        Playing {
            weight: self.weight + (o.weight - self.weight) * k,
            turns,
            ..*o
        }
    }

    /// One frame on. Gives the pose of the clip, and how much of the way to it the body has to go.
    pub fn tick(&mut self, f: &Fighter, manner: Manner, phase: f32, time: u32) -> Option<(Pose, f32)> {
        let Some(s) = shown(f, manner, phase, time) else {
            if self.id != 0 {
                let soon = matches!(f.action, Action::Attack { .. } | Action::Hurt { .. } | Action::JumpSquat { .. });
                (self.id, self.left) = (0, if soon { OUT.1 } else { OUT.0 });
            }
            self.weight = if self.left > 1 {
                self.weight * (1.0 - 1.0 / self.left as f32)
            } else {
                0.0
            };
            self.left = self.left.saturating_sub(1);
            return None;
        };
        if self.id != s.id {
            (self.id, self.left) = (s.id, s.into);
        }
        let left = self.left as f32;
        let k = if self.left > 1 && f.action == Action::Idle {
            1.0 - smooth(left - 1.0, s.into as f32) / smooth(left, s.into as f32)
        } else {
            1.0 / left.max(1.0)
        };
        self.left = self.left.saturating_sub(1);
        self.turns = if self.weight > 0.0 {
            mix(&self.turns, &s.turns, k)
        } else {
            s.turns
        };
        self.weight += (1.0 - self.weight) * k;
        Some((s.pose, k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palms_never_fold_back_onto_the_forearm() {
        let bones = crate::data::skeleton(Kind::Third).0;
        for clip in THIRD.iter() {
            for (turns, _) in &clip.frames {
                for (hand, bone) in turns[12..14].iter().zip([Bone::LowerArmL, Bone::LowerArmR]) {
                    let axis = bones[bone as usize].dir;
                    assert!(axis.dot(*hand * axis) > 0.4, "{} {bone:?}", clip.name);
                }
            }
        }
    }

    #[test]
    fn every_clip_is_there_and_as_long_as_its_move() {
        use Move::*;
        let all = [
            Jab1,
            Jab2,
            Jab3,
            DashAttack,
            ForwardTilt,
            UpTilt,
            DownTilt,
            ForwardSmash,
            UpSmash,
            DownSmash,
            Nair,
            Fair,
            Bair,
            Uair,
            Dair,
            Bolt,
            Rush,
            Rise,
            Discharge,
            SkySpin,
            SkyLance,
            SkyArc,
            SkyDrop,
        ];
        for m in all {
            let name = &format!("{m:?}");
            let c = THIRD.iter().find(|c| c.name == *name).expect(name);
            let long = crate::data::move_data(Kind::Third, m).expect(name).total as usize;
            assert!(c.frames.len() > long, "{name}: {} frames for {long}", c.frames.len());
        }
        for (name, long) in [
            ("Run", RUN as usize),
            ("Walk", RUN as usize),
            ("Idle", IDLE as usize),
            ("Crouch", IDLE as usize),
        ] {
            let c = THIRD.iter().find(|c| c.name == name).expect(name);
            assert!(c.round && c.frames.len() == long, "{name}");
        }
    }
}
