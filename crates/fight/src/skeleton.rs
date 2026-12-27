//! Bends a skeleton into a pose. The fight solves the few bones that can hit or be hit; the renderer
//! solves every bone of the model with the same code.
//!
//! Model space: right, up, and backward from the feet, in metres, as in the model files.

use crate::pose::Pose;
use glam::{EulerRot, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// The bones a box can ride on, by the names they have in the model files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bone {
    Root,
    Pelvis,
    #[serde(rename = "spine_01")]
    Spine1,
    #[serde(rename = "spine_02")]
    Spine2,
    #[serde(rename = "spine_03")]
    Spine3,
    /// A robot's shell.
    Body,
    Rotor,
    #[serde(rename = "neck_01")]
    Neck,
    Head,
    #[serde(rename = "clavicle_l")]
    ClavicleL,
    #[serde(rename = "clavicle_r")]
    ClavicleR,
    #[serde(rename = "upperarm_l")]
    UpperArmL,
    #[serde(rename = "upperarm_r")]
    UpperArmR,
    #[serde(rename = "lowerarm_l")]
    LowerArmL,
    #[serde(rename = "lowerarm_r")]
    LowerArmR,
    HandL,
    HandR,
    ThighL,
    ThighR,
    CalfL,
    CalfR,
    FootL,
    FootR,
}

/// How many there are.
pub const BONES: usize = Bone::FootR as usize + 1;

impl Bone {
    pub fn role(self) -> Role {
        use Bone::*;
        match self {
            Root => Role::Root,
            Pelvis => Role::Pelvis,
            Spine1 => Role::Spine(0.25),
            Spine2 => Role::Spine(0.35),
            Spine3 => Role::Spine(0.4),
            Body => Role::Spine(1.0),
            Neck => Role::Head(0.4),
            Head => Role::Head(0.6),
            Rotor => Role::Rotor,
            ClavicleL => Role::Shoulder(0),
            ClavicleR => Role::Shoulder(1),
            UpperArmL => Role::Upper(0),
            UpperArmR => Role::Upper(1),
            LowerArmL => Role::Fore(0),
            LowerArmR => Role::Fore(1),
            HandL => Role::Hand(0),
            HandR => Role::Hand(1),
            ThighL => Role::Thigh(0),
            ThighR => Role::Thigh(1),
            CalfL => Role::Calf(0),
            CalfR => Role::Calf(1),
            FootL => Role::Foot(0),
            FootR => Role::Foot(1),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Root,
    Pelvis,
    /// Takes this share of the chest's turn.
    Spine(f32),
    Head(f32),
    Rotor,
    /// Goes some of the way with its arm, forward and up.
    Shoulder(usize),
    Upper(usize),
    Fore(usize),
    Hand(usize),
    Thigh(usize),
    Calf(usize),
    Foot(usize),
    /// Finger joint: curls around this axis by this much.
    Finger(Vec3, f32),
    Follow,
}

/// A bone as the model was made. Parents come before their children.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub parent: Option<usize>,
    pub role: Role,
    pub pos: Vec3,
    /// Direction to the next joint in the limb, how far it is, and how long the next one is.
    pub dir: Vec3,
    pub len: f32,
    pub next: f32,
}

impl Rest {
    pub fn new(parent: Option<usize>, role: Role, pos: Vec3) -> Self {
        Self {
            parent,
            role,
            pos,
            dir: Vec3::Y,
            len: 0.0,
            next: 0.4,
        }
    }
}

/// Find out how the limbs are laid out. Gives the middle of the hips.
/// `end` is where a robot's lower arm stops, if it has one.
pub fn link(bones: &mut [Rest]) -> Vec3 {
    let find = |b: &[Rest], r: Role| b.iter().find(|b| b.role == r).map(|b| b.pos);
    for i in 0..bones.len() {
        let next = match bones[i].role {
            Role::Upper(s) => Role::Fore(s),
            Role::Fore(s) => Role::Hand(s),
            Role::Thigh(s) => Role::Calf(s),
            Role::Calf(s) => Role::Foot(s),
            _ => continue,
        };
        if let Some(p) = find(bones, next) {
            let d = p - bones[i].pos;
            (bones[i].dir, bones[i].len) = (d.normalize_or(Vec3::Y), d.length());
        }
    }
    for i in 0..bones.len() {
        let next = match bones[i].role {
            Role::Upper(s) => Role::Fore(s),
            Role::Thigh(s) => Role::Calf(s),
            _ => continue,
        };
        if let Some(len) = bones.iter().find(|b| b.role == next).map(|b| b.len) {
            bones[i].next = len;
        }
    }
    let hip = |s| find(bones, Role::Thigh(s));
    hip(0).zip(hip(1)).map_or(Vec3::Y, |(a, b)| (a + b) * 0.5)
}

/// Where a bone has got to. `turn` is from its place in the model as made.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Posed {
    pub pos: Vec3,
    pub turn: Quat,
    /// Grows it and everything beyond it.
    pub size: f32,
}

impl Posed {
    pub const REST: Self = Self {
        pos: Vec3::ZERO,
        turn: Quat::IDENTITY,
        size: 1.0,
    };
}

/// What the whole body is doing on top of its pose.
#[derive(Clone, Copy, Debug, Default)]
pub struct Extra {
    pub spin: Vec3,
    pub rotor: f32,
    pub phase: f32,
    /// How the ground climbs to the right and forward.
    pub slope: Vec2,
}

/// (right, up, forward) to model axes, and back.
pub fn model(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, -p.z)
}

/// (forward, right turn, right lean) to a rotation.
pub fn tilt(a: Vec3) -> Quat {
    Quat::from_euler(EulerRot::YXZ, -a.y, -a.x, -a.z)
}

/// Elbow or knee position for a limb from `a` reaching for `t`.
fn joint(a: Vec3, t: Vec3, upper: f32, lower: f32, pole: Vec3) -> Vec3 {
    let d = t - a;
    let len = d.length().clamp((upper - lower).abs() + 0.01, (upper + lower) * 0.998);
    let dir = d.normalize_or(Vec3::NEG_Y);
    let along = (upper * upper - lower * lower + len * len) / (2.0 * len);
    let out = (upper * upper - along * along).max(0.0).sqrt();
    a + dir * along + (pole - dir * pole.dot(dir)).normalize_or(Vec3::Z) * out
}

pub fn solve(bones: &[Rest], hips: Vec3, p: &Pose, x: &Extra, out: &mut [Posed]) {
    let lean = tilt(x.spin) * tilt(p.lean);
    let origin = hips + model(p.hips);
    // Hands and feet are given for an upright body, then tilted with it. The hip offset does not
    // move them: a crouch keeps the feet where they are.
    let place = |t: Vec3| {
        let c = Vec3::new(0.0, hips.y, 0.0);
        c + lean * (model(t) - c) + if p.lean.x.abs() > 1.0 { model(p.hips) } else { Vec3::ZERO }
    };
    // A robot's spikes point wherever it wants.
    let human = bones.iter().any(|b| matches!(b.role, Role::Fore(_)));
    let mut middle = [[Vec3::ZERO; 2]; 2];
    let mut hands = p.hands.map(place);
    for (i, b) in bones.iter().enumerate() {
        let up = b.parent.map_or(Posed::REST, |q| out[q]);
        let from = b.parent.map_or(Vec3::ZERO, |q| bones[q].pos);
        let pt = up.turn;
        let mut pos = up.pos + pt * (b.pos - from) * up.size;
        // Swing the parent's orientation the short way onto the new direction.
        let aim = |to: Vec3| Quat::from_rotation_arc((pt * b.dir).normalize(), to.normalize_or(pt * b.dir)) * pt;
        let mut size = up.size;
        let turn = match b.role {
            Role::Root => {
                pos = origin - lean * hips;
                lean
            }
            Role::Pelvis => pt * tilt(p.pelvis + Vec3::new(0.0, p.chest.y * 0.35, 0.0)),
            Role::Spine(s) => pt * tilt(Vec3::new(p.chest.x, p.chest.y * 0.65, p.chest.z) * s),
            Role::Head(s) => {
                size *= 1.0 - 0.6 * p.tuck * if s < 0.5 { 1.0 } else { 0.0 };
                pt * tilt(p.head * s)
            }
            Role::Rotor => {
                let bob = libm::sinf(x.phase * 2.0) * 0.08 - p.lean.x * 0.15;
                pt * Quat::from_rotation_y(x.rotor) * tilt(Vec3::new(bob, 0.0, 0.0))
            }
            Role::Shoulder(s) if human => {
                let side = if s == 0 { -1.0 } else { 1.0 };
                let to = pt.inverse() * (hands[s] - pos) / 0.7;
                pt * Quat::from_rotation_y(side * (-to.z).clamp(-0.4, 1.0) * 0.28)
                    * Quat::from_rotation_z(side * to.y.clamp(0.0, 1.0) * 0.40)
            }
            Role::Upper(s) => {
                let side = if s == 0 { -1.0 } else { 1.0 };
                // An arm belongs to the chest: it goes only so far behind it, and the less the higher it is.
                let chest = bones[i].parent.and_then(|q| bones[q].parent).map_or(pt, |q| out[q].turn);
                let mut to = chest.inverse() * (hands[s] - pos);
                let high = (to.y / (b.len + b.next)).clamp(-1.0, 1.0);
                let most = 0.26 - 0.20 * (1.0 + high).min(1.0);
                if human && to.z > most {
                    to.z = most + (to.z - most) * 0.12;
                    hands[s] = pos + chest * to;
                }
                // The elbow hangs down and out. Under a raised hand it points out and ahead.
                let hang = Vec3::new(side * 0.7, -1.0, 0.35).lerp(Vec3::new(side * 0.35, -1.0, 0.75), p.elbows);
                let pole = chest * hang.lerp(Vec3::new(side, -0.15, -0.45), high.max(0.0));
                size *= 1.0 - 0.92 * p.tuck;
                middle[0][s] = joint(pos, hands[s], b.len, b.next, pole);
                aim(middle[0][s] - pos)
            }
            Role::Fore(s) => aim(hands[s] - pos),
            Role::Hand(s) => {
                size *= p.fists[s];
                pt
            }
            Role::Thigh(s) => {
                let side = if s == 0 { -1.0 } else { 1.0 };
                let pole = lean * Vec3::new(side * 0.22, 0.0, -1.0);
                size *= 1.0 - 0.92 * p.tuck;
                middle[1][s] = joint(pos, place(p.feet[s]), b.len, b.next, pole);
                aim(middle[1][s] - pos)
            }
            Role::Calf(s) => aim(place(p.feet[s]) - pos),
            Role::Foot(s) => {
                size *= p.paws[s];
                // Flat to the ground unless told otherwise.
                let flat = lean * tilt(Vec3::new(p.toes[s] - libm::atanf(x.slope.y), 0.0, 0.0));
                // Off the ground it belongs to the shin, and goes no further than an ankle does.
                let free = ((place(p.feet[s]).y - 0.16) / 0.24).clamp(0.0, 1.0);
                if human && free > 0.0 {
                    let toe = pt.inverse() * flat * Vec3::NEG_Z;
                    let pitch = libm::atan2f(-toe.y, -toe.z).clamp(-0.45, 0.95);
                    let aside = libm::asinf(toe.x.clamp(-1.0, 1.0)).clamp(-0.25, 0.25);
                    flat.slerp(pt * tilt(Vec3::new(pitch, aside, 0.0)), free)
                } else {
                    flat
                }
            }
            Role::Finger(axis, amount) => pt * Quat::from_axis_angle(axis, amount * p.fist),
            Role::Follow | Role::Shoulder(_) => pt,
        };
        out[i] = Posed {
            pos,
            turn: turn.normalize(),
            size,
        };
    }
}
