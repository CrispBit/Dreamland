//! A fighter's body from frame to frame: the pose it is moving through and where its bones are.

use crate::ball;
use crate::clip::Playing;
use crate::data::{Hit, Spot, skeleton};
use crate::fighter::flat;
use crate::num::Trig;
use crate::pose::{self, Legs, Manner, Pose, legs};
use crate::shape::Solid;
use crate::skeleton::{BONES, Bone, Extra, Posed, model, solve, tilt};
use crate::{Action, Fighter, Kind};
use glam::{Mat3, Quat, Vec2, Vec3};
use serde::Serialize;
use std::f32::consts::{PI, TAU};

/// The turn around the vertical that makes a model look along `facing`.
pub fn yaw_of(facing: Vec2) -> f32 {
    libm::atan2f(-facing.x, -facing.y)
}

/// A foot of somebody who stands: where on the floor it is, or the step it is taking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Foot {
    down: bool,
    /// Its ankle over a flat foot, in the world.
    at: Vec2,
    from: Vec2,
    /// Frames of a step left, and all there were.
    step: (u8, u8),
    /// The heel comes up over the ball of the foot by this.
    pitch: f32,
    /// How far it still is from where the pose has it, for coming off the floor without a jerk.
    off: Vec3,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Body {
    pub now: Pose,
    /// The pose of the last frame, for drawing between two frames.
    pub last: Pose,
    /// How fast every part of it is moving.
    flow: Pose,
    /// The pose before his feet were put on the floor.
    free: Pose,
    soles: [Foot; 2],
    /// Pairs are (last frame, this frame).
    pub spin: (Vec3, Vec3),
    pub yaw: (f32, f32),
    pub rotor: (f32, f32),
    /// Stretch of the whole body along (right, up, forward).
    pub stretch: (Vec3, Vec3),
    /// How far along its steps it is.
    pub phase: f32,
    /// A robot's springs: height and speed.
    spring: (f32, f32),
    /// Frames spent walking or running without a break.
    moving: u32,
    bank: f32,
    /// Curled up on the last frame.
    curled: bool,
    time: u32,
    /// How much higher the fighter has just been put than its limbs are.
    fall: f32,
    /// The animation he is in, on the last frame and on this one.
    pub clip: (Playing, Playing),
    bones: [[Posed; BONES]; 2],
}

/// Sliding faster than this without doing anything, he puts no foot down.
const RIDE: f32 = 0.06;

impl Body {
    pub fn new(kind: Kind, facing: Vec2) -> Self {
        let p = pose::stance(kind, 0.0);
        let mut b = Self {
            now: p,
            last: p,
            flow: Pose::STILL,
            free: p,
            soles: Default::default(),
            spin: Default::default(),
            yaw: (yaw_of(facing), yaw_of(facing)),
            rotor: (0.0, 0.0),
            stretch: (Vec3::ONE, Vec3::ONE),
            phase: 0.0,
            spring: (1.0, 0.0),
            moving: 0,
            bank: 0.0,
            curled: false,
            time: 0,
            fall: 0.0,
            clip: (Playing::NONE, Playing::NONE),
            bones: [[Posed::REST; BONES]; 2],
        };
        b.solve(kind);
        b.bones[0] = b.bones[1];
        b
    }

    fn solve(&mut self, kind: Kind) {
        let (bones, hips) = skeleton(kind);
        self.bones[0] = self.bones[1];
        let x = Extra {
            spin: self.spin.1,
            rotor: self.rotor.1,
            phase: self.phase,
            slope: Vec2::ZERO,
            clip: self.clip.1,
        };
        solve(bones, hips, &self.now, &x, &mut self.bones[1]);
    }

    /// The fighter was put this much higher, onto a floor its feet had reached: leave them there.
    pub fn drop(&mut self, by: f32) {
        self.fall = by.clamp(0.0, 0.5);
    }

    /// One frame. Call it after the fighter has acted and moved.
    pub fn tick(&mut self, f: &Fighter, manner: Manner) {
        self.time += 1;
        let t = self.time as f32 / 60.0;
        self.last = self.now;
        self.clip.0 = self.clip.1;
        let fall = std::mem::take(&mut self.fall);
        if fall > 0.0 {
            let p = &mut self.free;
            p.hips.y -= fall;
            p.hands.iter_mut().chain(&mut p.feet).for_each(|at| at.y -= fall);
        }
        self.spin.0 = self.spin.1;
        self.rotor.0 = self.rotor.1;
        self.yaw.0 = self.yaw.1;
        self.stretch.0 = self.stretch.1;
        // Turn the short way round, fast but not in a single frame.
        let mut off = (yaw_of(f.facing) - self.yaw.1 + PI).rem_euclid(TAU) - PI;
        if off.abs() > 2.6 {
            // Right round, and always past whoever is watching.
            let viewer = (yaw_of(-crate::world::up(f.right)) - self.yaw.1 + PI).rem_euclid(TAU) - PI;
            off = if viewer < 0.0 { -off.abs() } else { off.abs() };
        }
        self.yaw.1 += off
            * if matches!(f.action, Action::Attack { .. } | Action::Hurt { .. }) {
                0.85
            } else if f.action == Action::Dash {
                // A dash back whips him round on the foot he has down.
                0.7
            } else {
                0.42
            };
        // Robots are sprung.
        if f.kind != Kind::Third {
            let kick = match f.action {
                Action::Land { .. } if f.frame == 1 => -0.075,
                Action::JumpSquat { .. } if f.frame <= 1 => -0.06,
                Action::Hurt { .. } if f.hitlag > 0 && f.frame == 0 => -0.03,
                Action::Air if f.frame == 1 => 0.05,
                _ => 0.0,
            };
            // The round one is all give.
            let kick = if f.kind == Kind::Ball { kick * 1.7 } else { kick };
            self.spring.1 = (self.spring.1 + kick + (1.0 - self.spring.0) * 0.28) * 0.78;
            self.spring.0 = (self.spring.0 + self.spring.1).clamp(0.72, 1.25);
        }
        if f.hitlag > 0 {
            // The freeze is the picture of the hit: the blow is fully out, the victim already
            // reels, and rattles less and less until it is let go.
            let reeling = matches!(f.action, Action::Hurt { .. } | Action::ShieldStun { .. });
            if reeling || matches!(f.action, Action::Attack { .. }) {
                let mut g = pose::goal(f, manner, self.phase, t);
                let mut rate = if reeling { 0.7 } else { 0.55 };
                if let Some((pose, k)) = self.clip.1.tick(f, manner, self.phase, self.time) {
                    (g.pose, rate) = (pose, k);
                }
                self.free = self.free.lerp(&g.pose, rate);
                self.stand(f, &g.pose);
            }
        } else {
            self.advance(f, manner, t);
        }
        let (tall, wide) = (self.spring.0, 1.0 / self.spring.0.sqrt());
        self.stretch.1 = self.now.body * Vec3::new(wide, tall, wide);
        self.solve(f.kind);
    }

    fn advance(&mut self, f: &Fighter, manner: Manner, t: f32) {
        let speed = flat(f.vel).length();
        let moving = matches!(f.action, Action::Walk | Action::Dash | Action::Run)
            || matches!(f.action, Action::RunTurn { to } if flat(f.vel).dot(to) > 0.0);
        if f.action == Action::Dash && f.frame <= 1 && f.kind == Kind::Third {
            self.phase = pose::push_off(speed * 60.0);
        }
        let turning = if f.kind == Kind::Ball { ball::turning(f) } else { 0.0 };
        if turning != 0.0 && !self.curled {
            // From wherever it is now.
            self.phase = self.spin.1.x;
        }
        self.phase += if turning != 0.0 {
            turning
        } else {
            speed * pose::pace(f.kind, speed * 60.0)
        };
        self.phase %= TAU * 64.0;
        let mut g = pose::goal(f, manner, self.phase, t);
        if f.kind == Kind::Ball {
            self.curled = g.spin.x != 0.0;
            if !self.curled && self.spin.1.x != 0.0 {
                g.spin.x = ball::unwind(self.spin.1).x;
            }
        }
        let clip = self.clip.1.tick(f, manner, self.phase, self.time);
        if let Some((pose, _)) = clip {
            g.pose = pose;
        }
        let moving = moving && !self.curled;
        self.moving = if moving { self.moving + 1 } else { 0 };
        if moving {
            // Ease into the stride, then follow it exactly: trailing behind would drag the feet.
            g.rate = (0.3 + self.moving as f32 * 0.07).min(1.0);
            // Lean into a turn.
            let turn = self.yaw.1 - self.yaw.0;
            self.bank += ((-turn * speed * 14.0).clamp(-0.28, 0.28) - self.bank) * 0.2;
            g.pose.lean.z = self.bank;
            if let Some((_, k)) = clip {
                g.rate = g.rate.max(k);
            }
        } else {
            self.bank *= 0.8;
        }
        if let Some((_, k)) = clip.filter(|_| !moving) {
            self.free.snap(&mut self.flow, &g.pose, k);
        } else if moving || g.rate >= 0.8 || g.spin != Vec3::ZERO {
            self.free.snap(&mut self.flow, &g.pose, g.rate);
        } else {
            let floor = [0, 1].map(|i| self.free.feet[i].y.min(g.pose.feet[i].y));
            self.free.follow(&mut self.flow, &g.pose, g.rate);
            if f.grounded {
                for (i, y) in floor.into_iter().enumerate() {
                    self.free.feet[i].y = self.free.feet[i].y.max(y);
                }
            }
        }
        self.stand(f, &g.pose);
        // Coming out of a finished spin, there is nothing to unwind.
        self.spin.1 = g.spin;
        if (g.spin - self.spin.0).length() > 2.0 {
            self.spin.0 = g.spin;
        }
        // Only the flyer's leaves are for flying. They stop when it is stunned.
        self.rotor.1 += match f.action {
            _ if f.kind != Kind::Flyer => 0.0,
            // Worn out: they barely turn, then pick up as they rest.
            _ if f.spent => 0.08 + f.lift * 0.004,
            Action::Attack { .. } => 1.1,
            Action::Hurt { .. } | Action::Down | Action::Dizzy | Action::Blackout { .. } => 0.15,
            _ => 0.8,
        };
    }

    /// Puts feet on the floor. A foot he stands on stays where it is, whatever the rest of him
    /// does: its heel comes up when the leg gets too short, and when he has moved on too far it steps.
    fn stand(&mut self, f: &Fighter, goal: &Pose) {
        self.now = self.free;
        let Legs {
            hip: high,
            side,
            long,
            sole,
            ball,
            heel: behind,
        } = legs(f.kind);
        let steady = f.grounded
            && self.spin.1 == Vec3::ZERO
            && self.now.lean.x.abs() < 0.9
            && self.now.tuck < 0.1
            && matches!(
                f.action,
                Action::Idle
                    | Action::Attack { .. }
                    | Action::Crouch
                    | Action::Land { .. }
                    | Action::JumpSquat { .. }
                    | Action::Shield
                    | Action::Lower
                    | Action::Parry
                    | Action::Grab
                    | Action::Holding { .. }
                    | Action::Throwing { .. }
            )
            // Caught on the spot, or up out of a roll.
            || f.grounded
                && f.kind == Kind::Third
                && match f.action {
                    Action::Tech { dir } => dir == Vec2::ZERO || f.frame > 15,
                    Action::Roll { .. } => f.frame > 15,
                    _ => false,
                };
        let c = Vec3::Y * high;
        let (lean, to) = (tilt(self.now.lean), tilt(goal.lean));
        let (sin, cos) = self.yaw.1.both();
        let ground = |p: Vec3| Vec2::new(f.pos.x + cos * p.x + sin * p.z, f.pos.z + cos * p.z - sin * p.x);
        let back = |w: Vec2| {
            let d = w - Vec2::new(f.pos.x, f.pos.z);
            Vec2::new(cos * d.x - sin * d.y, sin * d.x + cos * d.y)
        };
        // He is on his way somewhere: feet are put where he will be, not where he is.
        let v = flat(f.vel);
        let own = matches!(f.action, Action::Attack { .. }) && f.move_data().is_some_and(|(_, d)| d.plant.is_some());
        let slide = if own {
            Vec2::ZERO
        } else {
            v * (v.length() / (2.0 * f.stats().traction)).min(9.0)
        }
        .clamp_length_max(0.8);
        // Sliding fast, as out of a wavedash, he rides it: his feet go with him.
        let steady = steady && (v.length() < RIDE || matches!(f.action, Action::Attack { .. }));
        let still = f.hitlag > 0;
        // A foot that strikes is no foot to stand on, however low it goes.
        let strikes = |leg: [Bone; 2]| {
            matches!(f.action, Action::Attack { .. })
                && f.move_data().is_some_and(|(_, d)| {
                    let with = |h: &&Hit| leg.contains(&h.a.bone()) || leg.contains(&h.b.bone());
                    let mine = || d.hits.iter().filter(with);
                    let first = mine().map(|h| h.frames.0).min().unwrap_or(u16::MAX);
                    let last = mine().map(|h| h.frames.1).max().unwrap_or(0);
                    f.frame + 3 >= first && f.frame <= last + 2
                })
        };
        let strikes = [strikes([Bone::CalfL, Bone::FootL]), strikes([Bone::CalfR, Bone::FootR])];
        for (i, strikes) in strikes.into_iter().enumerate() {
            let side = if i == 0 { -side } else { side };
            let mut s = self.soles[i];
            let free = c + lean * (model(self.now.feet[i]) - c);
            let want = c + to * (model(goal.feet[i]) - c);
            let mut pitch = self.now.toes[i] + self.now.lean.x;
            let mut real = free + s.off;
            let spot = ground(want) + slide;
            if s.down && (s.at - spot).length() > 1.6 {
                s = Foot::default();
            }
            if !steady || strikes || want.y > sole + 0.12 {
                // Kicking, jumping, running: as the pose has it, soon.
                s.off *= if still { 1.0 } else { 0.55 };
                if s.off.length() < 0.004 {
                    s.off = Vec3::ZERO;
                }
                (s.down, s.step, s.pitch) = (false, (0, 0), pitch);
            } else {
                if !s.down && s.step.1 == 0 {
                    // Coming down: it takes the rest of the way as a step.
                    let near = real.y < sole + 0.04 && (ground(real) - spot).length() < 0.12;
                    (s.at, s.from, s.down) = (ground(real), ground(real), near);
                    // Whoever comes down on the points of their feet has them turned up by the floor.
                    s.pitch = s.pitch.min(pitch).min((real.y - sole).max(0.0) / ball);
                    if !near {
                        s.step = (4, 4);
                    }
                }
                let far = (spot - s.at).length();
                let other = self.soles[1 - i];
                // Whoever strikes pushes off the back foot: its toes stay, and drag after him when the leg is out.
                let least = match f.action {
                    Action::Idle => 0.09,
                    Action::Attack { .. } if want.z > 0.0 && slide.length() > 0.03 => f32::MAX,
                    _ => 0.14,
                };
                // One after the other, unless there is no time for that.
                if s.down && !still && far > least && (other.step.0 == 0 || far > 0.45) {
                    let frames = (3.0 + far * 7.0).clamp(4.0, 7.0) as u8;
                    (s.down, s.step, s.from) = (false, (frames, frames), s.at);
                }
                let rest = (want.y - sole).clamp(0.0, 0.10) / ball;
                let mut lift = 0.0;
                if !s.down {
                    if !still {
                        s.step.0 = s.step.0.saturating_sub(1);
                    }
                    let k = 1.0 - s.step.0 as f32 / s.step.1.max(1) as f32;
                    s.at = s.from.lerp(spot, k * k * (3.0 - 2.0 * k));
                    lift = (k * PI).sine() * (0.05 + (spot - s.from).length() * 0.22).min(0.16);
                    if s.step.0 == 0 {
                        (s.down, s.step) = (true, (0, 0));
                    }
                }
                // The ankle, from the ball of the foot, which does not move while the heel comes up.
                let at = back(s.at);
                let ankle = |pitch: f32| {
                    let (s, c) = pitch.both();
                    Vec3::new(at.x, ball * s + sole * c + lift, at.y - (ball - ball * c + sole * s))
                };
                let hip = |p: &Pose| Vec3::new(p.hips.x + side, high + p.hips.y, -p.hips.z);
                let heel = if matches!(f.action, Action::Land { .. }) {
                    rest
                } else {
                    pitch.max(rest)
                }
                .clamp(0.0, 1.0);
                s.pitch += (heel - s.pitch) * if still { 0.0 } else { 0.35 };
                s.pitch = s.pitch.clamp(0.0, 1.15);
                while (hip(&self.now) - ankle(s.pitch)).length() > long && s.pitch < 1.15 {
                    s.pitch += 0.05;
                }
                // Still too far: he sinks a little, and after that the toes drag.
                let mut sunk = 0.0;
                while (hip(&self.now) - ankle(s.pitch)).length() > long && sunk < 0.06 {
                    self.now.hips.y -= 0.01;
                    sunk += 0.01;
                }
                real = ankle(s.pitch);
                let d = real - hip(&self.now);
                if d.length() > long {
                    let pulled = hip(&self.now) + d * (long / d.length());
                    let gone = ground(pulled) - ground(real);
                    s.at += gone;
                    real = pulled.with_y(real.y);
                }
                pitch = s.pitch;
                s.off = real - free;
            }
            // Nothing goes through the floor.
            if f.grounded && self.now.tuck < 0.1 && (self.spin.1.x, self.spin.1.z) == (0.0, 0.0) {
                let (up, flat) = pitch.both();
                let low = if pitch > 0.0 {
                    ball * up + sole * flat
                } else {
                    -behind * up + sole * flat
                };
                real.y = real.y.max(low);
            }
            if real != free {
                self.now.feet[i] = model(c + lean.inverse() * (real - c));
            }
            if s.down {
                // What squashes the body must not push its feet apart.
                let wide = 1.0 / self.spring.0.sqrt();
                self.now.feet[i].x /= self.now.body.x * wide;
                self.now.feet[i].z /= self.now.body.z * wide;
            }
            self.now.toes[i] = pitch - self.now.lean.x;
            self.soles[i] = s;
        }
    }

    /// A spot in the world for a fighter standing at `pos`, on this frame or the last, and how much
    /// the bone it is on has grown.
    pub fn spot(&self, s: Spot, pos: Vec3, before: bool) -> (Vec3, f32) {
        let (yaw, stretch) = if before {
            (self.yaw.0, self.stretch.0)
        } else {
            (self.yaw.1, self.stretch.1)
        };
        let b = self.bones[usize::from(!before)][s.bone() as usize];
        let p = (b.pos + b.turn * model(s.offset()) * b.size) * stretch;
        let (s, c) = yaw.both();
        (pos + Vec3::new(c * p.x + s * p.z, p.y, c * p.z - s * p.x), b.size)
    }

    /// The two ends of a hitbox or a grab in the world.
    pub fn reach(&self, a: Spot, b: Spot, past: f32, pos: Vec3, before: bool) -> [Vec3; 2] {
        let (a, _) = self.spot(a, pos, before);
        let (b, size) = self.spot(b, pos, before);
        [a, b + (b - a).normalize_or_zero() * past * size]
    }

    /// Everywhere a fighter at `pos` can be hit. Each part is stretched the way its bone is.
    pub fn hurtboxes(&self, kind: Kind, pos: Vec3) -> impl Iterator<Item = Solid> + '_ {
        let turn = Mat3::from_quat(Quat::from_rotation_y(self.yaw.1));
        let stretch = self.stretch.1;
        crate::data::hurtboxes(kind).iter().map(move |h| {
            let (a, _) = self.spot(h.a, pos, false);
            let (b, size) = self.spot(h.b, pos, false);
            let bone = self.bones[1][h.b.bone() as usize].turn;
            let grown = h.radius * size;
            if stretch == Vec3::ONE && h.scale == Vec3::ONE {
                Solid::round(a, b, grown)
            } else {
                Solid::new(
                    a,
                    b,
                    turn * Mat3::from_diagonal(stretch) * Mat3::from_quat(bone) * Mat3::from_diagonal(h.scale * grown),
                )
            }
        })
    }
}
