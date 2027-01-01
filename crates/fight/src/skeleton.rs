//! Bends a skeleton into a pose. The fight solves the few bones that can hit or be hit; the renderer
//! solves every bone of the model with the same code.
//!
//! Model space: right, up, and backward from the feet, in metres, as in the model files.

use crate::clip::{self, Playing};
use crate::num::Trig;
use crate::pose::Pose;
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// The bones a box can ride on, by the names they have in the model files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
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
    /// What its limb folds round, and for the first bone of an arm where the hand is from it.
    pub hinge: Vec3,
    pub hand: Vec3,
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
            hinge: Vec3::X,
            hand: Vec3::NEG_Y,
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
    // Limbs fold the way the model has them: elbows as they are bent in it, knees round the way from hip to hip.
    for s in 0..2 {
        let joints = [Role::Upper(s), Role::Fore(s), Role::Hand(s)].map(|r| find(bones, r));
        if let [Some(a), Some(b), Some(c)] = joints {
            let hinge = (c - b).cross(b - a).normalize_or(Vec3::X);
            for bone in bones
                .iter_mut()
                .filter(|b| matches!(b.role, Role::Upper(t) | Role::Fore(t) if t == s))
            {
                (bone.hinge, bone.hand) = (hinge, (c - a).normalize_or(Vec3::NEG_Y));
            }
        }
    }
    let hips = find(bones, Role::Thigh(0)).zip(find(bones, Role::Thigh(1)));
    if let Some((a, b)) = hips {
        for bone in bones.iter_mut().filter(|b| matches!(b.role, Role::Thigh(_) | Role::Calf(_))) {
            bone.hinge = (b - a).normalize_or(Vec3::X);
        }
    }
    hips.map_or(Vec3::Y, |(a, b)| (a + b) * 0.5)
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
#[derive(Clone, Copy, Debug)]
pub struct Extra<'a> {
    pub previous: Option<(&'a [Posed; BONES], &'a crate::Fighter)>,
    /// When drawing between ticks, follow the solved joints instead of taking another step toward the pose.
    pub between: Option<(&'a [Posed; BONES], f32)>,
    pub spin: Vec3,
    pub rotor: f32,
    pub phase: f32,
    /// How the ground climbs to the right and forward.
    pub slope: Vec2,
    /// An animation that takes the place of the pose, as far as its weight goes.
    pub clip: Playing,
}

impl Default for Extra<'_> {
    fn default() -> Self {
        Self {
            previous: None,
            between: None,
            spin: Vec3::ZERO,
            rotor: 0.0,
            phase: 0.0,
            slope: Vec2::ZERO,
            clip: Playing::NONE,
        }
    }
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

/// Turns a bone that was made along `from`, in a limb that folds round `hinge`, to lie along `to` in one that
/// folds round `now`. So a limb always folds the way it was made to, and is never twisted round itself.
fn lay(from: Vec3, hinge: Vec3, to: Vec3, now: Vec3) -> Quat {
    let frame = |d: Vec3, h: Vec3| {
        let h = (h - d * d.dot(h)).normalize_or(d.any_orthonormal_vector());
        Mat3::from_cols(d, h, d.cross(h))
    };
    Quat::from_mat3(&(frame(to, now) * frame(from, hinge).transpose()))
}

fn bend([a, b]: [Quat; 2], [upper, lower]: [Quat; 2], k: f32) -> [Quat; 2] {
    let u = a.slerp(upper, k);
    let fold = (a.inverse() * b).slerp(upper.inverse() * lower, k);
    [u.normalize(), (u * fold).normalize()]
}

// A joint may turn about 70 degrees in a tick, both against its parent and against the torso.
const LIMIT: f32 = 0.81;

fn swing(last: [Quat; 2], target: [Quat; 2]) -> [Quat; 2] {
    let fold = |q: [Quat; 2]| q[0].inverse() * q[1];
    let dot = last[0]
        .dot(target[0])
        .abs()
        .min(last[1].dot(target[1]).abs())
        .min(fold(last).dot(fold(target)).abs());
    if dot >= LIMIT {
        return target;
    }
    let mut k = 0.61 / libm::acosf(dot);
    loop {
        let step = bend(last, target, k);
        if last[1].dot(step[1]).abs() >= LIMIT || k < 0.1 {
            return step;
        }
        k *= 0.75;
    }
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
    // A foot in an animation is turned as it is there, whatever its leg does. On the floor it turns on its ball.
    let mut feet = p.feet.map(place);
    let mut turned = [0.0; 2];
    let free = feet.map(|f| ((f.y - 0.16) / 0.24).clamp(0.0, 1.0));
    if x.clip.weight > 0.0 {
        for s in 0..2 {
            let ahead = x.clip.turns[clip::FEET + s] * Vec3::NEG_Z;
            turned[s] = libm::atan2f(-ahead.x, -ahead.z) * x.clip.weight * (1.0 - free[s]);
            let (sin, cos) = p.toes[s].both();
            let ball = Vec3::NEG_Z * (crate::pose::BALL * cos - crate::pose::SOLE * sin);
            feet[s] += lean * (ball - Quat::from_rotation_y(turned[s]) * ball);
        }
    }
    // A robot's spikes point wherever it wants.
    let human = bones.iter().any(|b| matches!(b.role, Role::Fore(_)));
    let mut middle = [[Vec3::ZERO; 2]; 2];
    let mut hinges = [[Vec3::X; 2]; 2];
    let mut hands = p.hands.map(place);
    // Upper arms as posed, without the animation.
    let mut posed = [Quat::IDENTITY; 2];
    for (i, b) in bones.iter().enumerate() {
        let up = b.parent.map_or(Posed::REST, |q| out[q]);
        let from = b.parent.map_or(Vec3::ZERO, |q| bones[q].pos);
        let pt = up.turn;
        let mut pos = up.pos + pt * (b.pos - from) * up.size;
        let mut size = up.size;
        let own = clip::index(b.role)
            .filter(|_| x.clip.weight > 0.0)
            .map(|c| if c < clip::FEET { pt } else { lean } * x.clip.turns[c]);
        let turn = match b.role {
            Role::Root => {
                pos = origin - lean * hips;
                lean
            }
            Role::Pelvis => pt * tilt(p.pelvis + Vec3::new(0.0, p.chest.y * 0.35, 0.0)),
            Role::Spine(s) => pt * tilt(Vec3::new(p.chest.x, p.chest.y * 0.65, p.chest.z) * s),
            Role::Head(s) => {
                // The tip of Orb's aerial must fit inside the tread.
                if s < 0.5 {
                    size *= 1.0 - 0.75 * p.tuck;
                }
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
                // An arm belongs to the chest: it goes only so far behind it, and the less the higher it is.
                let chest = bones[i].parent.and_then(|q| bones[q].parent).map_or(pt, |q| out[q].turn);
                let mut to = chest.inverse() * (hands[s] - pos);
                let high = (to.y / (b.len + b.next)).clamp(-1.0, 1.0);
                let most = 0.26 - 0.20 * (1.0 + high).min(1.0);
                if human && to.z > most {
                    to.z = most + (to.z - most) * 0.12;
                }
                let ahead = (b.hand * Vec3::new(0.5, 0.5, 0.0) + Vec3::NEG_Z).normalize();
                // An elbow folds only so far: a hand asked for in the shoulder itself is held in front of it.
                let (near, least) = (to.length(), 0.21);
                if human && near < least {
                    to = (to + ahead * (least - near)).normalize_or(ahead) * least;
                }
                hands[s] = pos + chest * to;
                // The elbow goes where the arm takes it: the shoulder is swung from how it was made straight to where
                // the hand is, without a twist. Then its weight pulls it down, and in for somebody who runs.
                let line = to.normalize_or(b.hand);
                let swung = Quat::from_rotation_arc(ahead, line) * Quat::from_rotation_arc(b.hand, ahead);
                let mut out = swung * b.hinge.cross(b.hand);
                out.x *= 1.0 - 0.6 * p.elbows;
                let out = chest * (out + Vec3::NEG_Y * 0.5);
                size *= 1.0 - 0.92 * p.tuck;
                middle[0][s] = joint(pos, hands[s], b.len, b.next, out);
                hinges[0][s] = (chest * line).cross(out);
                lay(b.dir, b.hinge, (middle[0][s] - pos).normalize(), hinges[0][s])
            }
            Role::Fore(s) => lay(b.dir, b.hinge, (hands[s] - pos).normalize_or(pt * b.dir), hinges[0][s]),
            Role::Hand(s) => {
                size *= p.fists[s];
                pt
            }
            Role::Thigh(s) => {
                // A knee folds round the way from hip to hip: it is in front of a leg that hangs, on top of one held
                // out ahead, and behind one that is thrown up. Half with the hips and half with where he faces.
                let side = if s == 0 { -1.0 } else { 1.0 };
                let reach = feet[s] - pos;
                if human && free[s] > 0.0 {
                    let short = ((b.len + b.next) * 0.55 - reach.length()).max(0.0);
                    feet[s] -= pt * Vec3::Y * (short * free[s]);
                }
                let line = (feet[s] - pos).normalize_or(lean * Vec3::NEG_Y);
                let mut across = lean * b.hinge + pt * b.hinge;
                if let Some(own) = own {
                    across = across.normalize_or(b.hinge).lerp(own * b.hinge, x.clip.weight);
                }
                let across = (across - line * line.dot(across)).normalize_or(lean * b.hinge);
                let mut out = across.cross(line) + across * side * 0.2;
                size *= 1.0 - 0.92 * p.tuck;
                let mut knee = joint(pos, feet[s], b.len, b.next, out);
                if own.is_some() {
                    let high = (knee - pos).dot(pt * Vec3::Y) / b.len;
                    if high > 0.1 {
                        out += across * side * ((high - 0.1) * 3.5).min(1.2);
                        knee = joint(pos, feet[s], b.len, b.next, out);
                    }
                }
                middle[1][s] = knee;
                hinges[1][s] = line.cross(out);
                lay(b.dir, b.hinge, (middle[1][s] - pos).normalize(), hinges[1][s])
            }
            Role::Calf(s) => lay(b.dir, b.hinge, (feet[s] - pos).normalize_or(pt * b.dir), hinges[1][s]),
            Role::Foot(s) => {
                size *= p.paws[s];
                // Flat to the ground unless told otherwise.
                let flat = lean * tilt(Vec3::new(p.toes[s] - libm::atanf(x.slope.y), -turned[s], 0.0));
                // Even in a clip, the shin may still be catching up with a kick.
                let lift = if x.previous.is_some_and(|(_, f)| !f.grounded) {
                    1.0
                } else {
                    free[s].max(((0.77 - pt.dot(flat).abs()) * 6.0).clamp(0.0, 1.0))
                };
                if human && lift > 0.0 {
                    let aim = own.map_or(flat, |q| flat.slerp(q, x.clip.weight));
                    let toe = pt.inverse() * aim * Vec3::NEG_Z;
                    let pitch = libm::atan2f(-toe.y, -toe.z).clamp(-0.45, 0.95);
                    let aside = libm::asinf(toe.x.clamp(-1.0, 1.0)).clamp(-0.25, 0.25);
                    flat.slerp(pt * tilt(Vec3::new(pitch, aside, 0.0)), lift)
                } else {
                    flat
                }
            }
            Role::Finger(axis, amount) => pt * Quat::from_axis_angle(axis, amount * p.fist),
            Role::Follow | Role::Shoulder(_) => pt,
        };
        // A leg reaches for its foot also in an animation, so that feet stay on the floor. The rest is as animated.
        let turn = match (own, b.role) {
            (None, _) | (_, Role::Thigh(_) | Role::Foot(_)) => turn,
            (Some(own), Role::Upper(s)) => {
                posed[s] = turn;
                turn.slerp(own, x.clip.weight)
            }
            // Between two bent elbows is a bent elbow, but only as the upper arm sees it.
            (Some(own), Role::Fore(s)) => (pt * posed[s].inverse() * turn).slerp(own, x.clip.weight),
            (Some(own), _) => turn.slerp(own, x.clip.weight),
        };
        out[i] = Posed {
            pos,
            turn: turn.normalize(),
            size,
        };
        if let Some((old, f)) = x.previous
            && let Some(parent) = b.parent
        {
            let tip = match b.role {
                Role::Hand(0) => Some((Bone::LowerArmL, Bone::HandL)),
                Role::Hand(_) => Some((Bone::LowerArmR, Bone::HandR)),
                Role::Foot(0) => Some((Bone::CalfL, Bone::FootL)),
                Role::Foot(_) => Some((Bone::CalfR, Bone::FootR)),
                _ => None,
            };
            if let Some((base, tip)) = tip {
                let from = |frame: &[Posed; BONES]| pt * frame[base as usize].turn.inverse() * frame[tip as usize].turn;
                let a = from(old);
                let dot = a.dot(out[i].turn).abs();
                if let Some((now, k)) = x.between {
                    out[i].turn = a.slerp(from(now), k).normalize();
                } else if dot < LIMIT {
                    out[i].turn = a.slerp(out[i].turn, 0.61 / libm::acosf(dot)).normalize();
                }
                continue;
            }
            let (base, start, end) = match b.role {
                Role::Fore(0) => (Bone::Spine3, Bone::UpperArmL, Bone::LowerArmL),
                Role::Fore(_) => (Bone::Spine3, Bone::UpperArmR, Bone::LowerArmR),
                Role::Calf(0) => (Bone::Pelvis, Bone::ThighL, Bone::CalfL),
                Role::Calf(_) => (Bone::Pelvis, Bone::ThighR, Bone::CalfR),
                _ => continue,
            };
            let Some(mut root) = bones[parent].parent else { continue };
            if matches!(bones[root].role, Role::Shoulder(_))
                && let Some(chest) = bones[root].parent
            {
                root = chest;
            }
            let carry = |frame: &[Posed; BONES]| {
                let q = out[root].turn * frame[base as usize].turn.inverse();
                [q * frame[start as usize].turn, q * frame[end as usize].turn]
            };
            let last = carry(old);
            let target = [up.turn, out[i].turn];
            let [mut upper, mut lower] = if let Some((now, k)) = x.between {
                bend(last, carry(now), k)
            } else {
                swing(last, target)
            };
            if [upper, lower] == target {
                continue;
            }
            if let Role::Calf(s) = b.role
                && x.between.is_none()
                && f.grounded
                && p.tuck < 0.1
            {
                let thigh = upper * (b.pos - from) * up.size;
                let shin = lower * b.dir * (b.len * size);
                let leg = crate::pose::legs(f.kind);
                let (sin, cos) = (p.toes[s] + p.lean.x).both();
                let sole = leg.sole * cos + (leg.ball * sin).max(-leg.heel * sin);
                // Lift a travelling foot before it plants, rather than scraping it along the floor.
                let step = (up.pos + thigh + shin - feet[s]).with_y(0.0).length();
                let height = feet[s].y.min(sole) + (step * 0.5).min(0.055) - up.pos.y;
                if thigh.y + shin.y < height {
                    // Bend both halves equally about the knee hinge until the sole clears.
                    let axis = upper * b.hinge;
                    let along = axis.y * axis.dot(thigh + shin);
                    let down = along - thigh.y - shin.y;
                    let bend = axis.cross(thigh - shin).y;
                    let radius = (down * down + bend * bend).sqrt().max(1e-6);
                    let angle = libm::acosf(((along - height) / radius).clamp(-1.0, 1.0)) - libm::atan2f(bend, down);
                    let room = (2.8 - thigh.angle_between(shin)).max(0.0) * 0.5;
                    let fold = Quat::from_axis_angle(axis, angle.clamp(0.0, room));
                    [upper, lower] = swing(last, [fold * upper, fold.inverse() * lower]);
                }
            }
            out[parent].turn = upper;
            out[i].pos = up.pos + upper * (b.pos - from) * up.size;
            out[i].turn = lower;
        }
    }
}
