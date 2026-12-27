//! A fighter's body from frame to frame: the pose it is moving through and where its bones are.

use crate::ball;
use crate::data::{Spot, skeleton};
use crate::fighter::flat;
use crate::num::Trig;
use crate::pose::{self, Manner, Pose};
use crate::shape::Solid;
use crate::skeleton::{BONES, Extra, Posed, model, solve};
use crate::{Action, Fighter, Kind};
use glam::{Mat3, Quat, Vec2, Vec3};
use serde::Serialize;
use std::f32::consts::{PI, TAU};

/// The turn around the vertical that makes a model look along `facing`.
pub fn yaw_of(facing: Vec2) -> f32 {
    libm::atan2f(-facing.x, -facing.y)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Body {
    pub now: Pose,
    /// The pose of the last frame, for drawing between two frames.
    pub last: Pose,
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
    bones: [[Posed; BONES]; 2],
}

impl Body {
    pub fn new(kind: Kind, facing: Vec2) -> Self {
        let p = pose::stance(kind, 0.0);
        let mut b = Self {
            now: p,
            last: p,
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
        let fall = std::mem::take(&mut self.fall);
        if fall > 0.0 {
            let p = &mut self.now;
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
            self.spring.1 = (self.spring.1 + kick + (1.0 - self.spring.0) * 0.28) * 0.78;
            self.spring.0 = (self.spring.0 + self.spring.1).clamp(0.72, 1.25);
        }
        if f.hitlag > 0 {
            // The freeze is the picture of the hit: the blow is fully out, the victim already
            // reels, and rattles less and less until it is let go.
            let reeling = matches!(f.action, Action::Hurt { .. } | Action::ShieldStun { .. });
            if reeling || matches!(f.action, Action::Attack { .. }) {
                let g = pose::goal(f, manner, self.phase, t);
                self.now = self.now.lerp(&g.pose, if reeling { 0.7 } else { 0.55 });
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
        let moving = moving && !self.curled;
        self.moving = if moving { self.moving + 1 } else { 0 };
        if moving {
            // Ease into the stride, then follow it exactly: trailing behind would drag the feet.
            g.rate = (0.3 + self.moving as f32 * 0.07).min(1.0);
            // Lean into a turn.
            let turn = self.yaw.1 - self.yaw.0;
            self.bank += ((-turn * speed * 14.0).clamp(-0.28, 0.28) - self.bank) * 0.2;
            g.pose.lean.z = self.bank;
        } else {
            self.bank *= 0.8;
        }
        self.now = self.now.lerp(&g.pose, g.rate);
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
