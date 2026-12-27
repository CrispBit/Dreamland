//! Animation. There are no clips: each action describes where the hands and feet should be, and
//! `skeleton.rs` bends the limbs to reach. It lives in this crate because hitboxes and hurtboxes ride on
//! the bones: what you see is what hits.
//!
//! Points are (right, up, forward) in metres from the ground under the fighter. Angles are
//! (forward, right turn, right lean) in radians.

use crate::ball;
use crate::data::{MoveData, THROW_RELEASE, Throw};
use crate::data::{Spot, hurtboxes, skeleton};
use crate::fighter::flat;
use crate::num::Trig;
use crate::skeleton::{BONES, Extra, Posed, model, solve, tilt};
use crate::{Action, Fighter, Kind, Move, Vec3};
use glam::Quat;
use serde::Serialize;
use std::f32::consts::{PI, TAU};

/// How someone stands when they are doing nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Manner {
    Ready,
    Calm,
    Talk,
    /// With a remote in both hands, pressing what is pressed.
    Steer {
        startled: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Pose {
    /// Moves the hips from their normal height.
    pub hips: Vec3,
    /// Tilts the whole body, limbs included, around the hips.
    pub lean: Vec3,
    /// Turns the hips against the chest.
    pub pelvis: Vec3,
    pub chest: Vec3,
    pub head: Vec3,
    /// Left, right.
    pub hands: [Vec3; 2],
    pub feet: [Vec3; 2],
    /// Toes down is positive.
    pub toes: [f32; 2],
    pub fist: f32,
    /// Elbows: 0 hang down and out, 1 point straight back like a runner's.
    pub elbows: f32,
    /// Stretches the whole body from the feet, along (right, up, forward). Whatever rides on the
    /// bones is stretched with them, hurtboxes too.
    pub body: Vec3,
    /// Size of each fist and foot. Their hurtboxes grow with them.
    pub fists: [f32; 2],
    pub paws: [f32; 2],
    /// How far arms, legs and head are drawn into the body. Only the round one can.
    pub tuck: f32,
}

/// The pose to move toward, how fast (0 to 1 per tick), and a spin that is applied directly.
pub struct Goal {
    pub pose: Pose,
    pub rate: f32,
    pub spin: Vec3,
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

impl Pose {
    pub fn lerp(&self, o: &Pose, k: f32) -> Pose {
        let two = |a: [Vec3; 2], b: [Vec3; 2]| [a[0].lerp(b[0], k), a[1].lerp(b[1], k)];
        let f = |a: f32, b: f32| a + (b - a) * k;
        Pose {
            hips: self.hips.lerp(o.hips, k),
            lean: self.lean.lerp(o.lean, k),
            pelvis: self.pelvis.lerp(o.pelvis, k),
            chest: self.chest.lerp(o.chest, k),
            head: self.head.lerp(o.head, k),
            hands: two(self.hands, o.hands),
            feet: two(self.feet, o.feet),
            toes: [f(self.toes[0], o.toes[0]), f(self.toes[1], o.toes[1])],
            fist: f(self.fist, o.fist),
            elbows: f(self.elbows, o.elbows),
            body: self.body.lerp(o.body, k),
            fists: [f(self.fists[0], o.fists[0]), f(self.fists[1], o.fists[1])],
            paws: [f(self.paws[0], o.paws[0]), f(self.paws[1], o.paws[1])],
            tuck: f(self.tuck, o.tuck),
        }
    }
}

/// How many numbers a pose is.
const N: usize = 39;

/// How parts follow: how quickly, and how much of their swing is taken out (1 stops on the mark, less goes
/// a little past it and comes back). Hips lead, the chest is after them, hands and head come last and
/// carry on longest: a body is moved from its middle, and nothing about it starts or stops all at once.
const HIPS: (f32, f32) = (1.30, 0.95);
const TRUNK: (f32, f32) = (1.15, 0.90);
const CHEST: (f32, f32) = (1.0, 0.85);
const HEAD: (f32, f32) = (0.85, 0.88);
const HAND: (f32, f32) = (0.95, 0.94);
const FOOT: (f32, f32) = (1.10, 1.0);
const REST: (f32, f32) = (1.0, 1.0);

impl Pose {
    pub const STILL: Pose = Pose::of([0.0; N]);

    const fn of(a: [f32; N]) -> Self {
        const fn at(a: &[f32; N], i: usize) -> Vec3 {
            v(a[i], a[i + 1], a[i + 2])
        }
        Pose {
            hips: at(&a, 0),
            lean: at(&a, 3),
            pelvis: at(&a, 6),
            chest: at(&a, 9),
            head: at(&a, 12),
            hands: [at(&a, 15), at(&a, 18)],
            feet: [at(&a, 21), at(&a, 24)],
            body: at(&a, 27),
            toes: [a[30], a[31]],
            fist: a[32],
            elbows: a[33],
            fists: [a[34], a[35]],
            paws: [a[36], a[37]],
            tuck: a[38],
        }
    }

    fn numbers(&self) -> [f32; N] {
        let mut a = [0.0; N];
        let points = [
            self.hips,
            self.lean,
            self.pelvis,
            self.chest,
            self.head,
            self.hands[0],
            self.hands[1],
            self.feet[0],
            self.feet[1],
            self.body,
        ];
        for (i, p) in points.iter().enumerate() {
            a[i * 3..i * 3 + 3].copy_from_slice(&p.to_array());
        }
        a[30..].copy_from_slice(&[
            self.toes[0],
            self.toes[1],
            self.fist,
            self.elbows,
            self.fists[0],
            self.fists[1],
            self.paws[0],
            self.paws[1],
            self.tuck,
        ]);
        a
    }

    fn part(i: usize) -> (f32, f32) {
        match i {
            0..3 => HIPS,
            3..9 => TRUNK,
            9..12 => CHEST,
            12..15 => HEAD,
            15..21 => HAND,
            21..27 => FOOT,
            _ => REST,
        }
    }

    /// One tick toward `goal`, each part with a weight and a speed of its own, which `speed` keeps.
    pub fn follow(&mut self, speed: &mut Pose, goal: &Pose, rate: f32) {
        let (mut x, mut v, to) = (self.held().numbers(), speed.numbers(), goal.held().numbers());
        // As long on the way as going `rate` of what is left each tick, but with a start and an end.
        let rate = rate.min(0.75);
        let pull = 2.0 * rate / (1.0 - rate);
        for i in 0..N {
            let (quick, damp) = Self::part(i);
            let w = pull * quick;
            v[i] = (v[i] + w * w * (to[i] - x[i])) / (1.0 + 2.0 * damp * w + w * w);
            x[i] += v[i];
        }
        (*self, *speed) = (Self::of(x).let_go(), Self::of(v));
    }

    /// Straight toward `goal`, for what has to be somewhere on time. It is left with the speed of that.
    pub fn snap(&mut self, speed: &mut Pose, goal: &Pose, rate: f32) {
        let was = self.held();
        let now = was.lerp(&goal.held(), rate);
        let (a, b) = (was.numbers(), now.numbers());
        *speed = Self::of(std::array::from_fn(|i| b[i] - a[i]));
        *self = now.let_go();
    }

    /// Where the chest is and how it is turned, the way `skeleton::solve` does it, before the lean.
    fn torso(&self) -> (Vec3, Quat) {
        let hips = if self.lean.x.abs() > 1.0 {
            Vec3::ZERO
        } else {
            tilt(self.lean).inverse() * model(self.hips)
        };
        let turn = tilt(self.pelvis + v(0.0, self.chest.y * 0.35, 0.0)) * tilt(self.chest * v(1.0, 0.65, 1.0));
        (hips + v(0.0, HIP, 0.0), turn)
    }

    /// The same with the hands as the chest sees them. Between two poses they go with the chest: arms that
    /// went by themselves would be dragged along behind a body that turns, like a doll's.
    fn held(&self) -> Self {
        let (at, turn) = self.torso();
        Self {
            hands: self.hands.map(|h| turn.inverse() * (model(h) - at)),
            ..*self
        }
    }

    fn let_go(&self) -> Self {
        let (at, turn) = self.torso();
        Self {
            hands: self.hands.map(|h| model(at + turn * h)),
            ..*self
        }
    }
}

pub fn stance(kind: Kind, t: f32) -> Pose {
    let breath = (t * 2.2).sine();
    match kind {
        // The round one starts from this too: `ball.rs`.
        Kind::Third | Kind::Ball => Pose {
            // On his toes: the weight goes from foot to foot, and the hands are never quite still.
            hips: v(
                (t * 2.6).sine() * 0.016,
                -0.10 + (t * 5.2).cosine() * 0.014,
                (t * 2.6).cosine() * 0.012,
            ),
            lean: Vec3::ZERO,
            pelvis: Vec3::ZERO,
            chest: v(0.15 + breath * 0.014, 0.42 + (t * 2.6).sine() * 0.035, 0.0),
            head: v(-0.07, -0.3 - (t * 2.6).sine() * 0.03, 0.0),
            hands: [
                v(
                    -0.13 + (t * 2.6 - 0.6).sine() * 0.012,
                    1.37 + (t * 5.2 - 0.9).cosine() * 0.017,
                    0.42 + (t * 2.6 - 0.9).cosine() * 0.016,
                ),
                v(
                    0.2 + (t * 2.6 - 0.9).sine() * 0.012,
                    1.29 + (t * 5.2 - 1.3).cosine() * 0.017,
                    0.24 + (t * 2.6 - 1.3).cosine() * 0.016,
                ),
            ],
            feet: [v(-0.15, 0.08, 0.25), v(0.2, 0.08, -0.27)],
            toes: [0.0, 0.12],
            fist: 1.0,
            elbows: 0.0,
            body: Vec3::ONE,
            fists: [1.0; 2],
            paws: [1.0; 2],
            tuck: 0.0,
        },
        Kind::Robot | Kind::Flyer => Pose {
            hips: v(0.0, -0.05 + breath * 0.01, 0.0),
            lean: Vec3::ZERO,
            pelvis: Vec3::ZERO,
            chest: v(0.03, 0.0, 0.0),
            head: Vec3::ZERO,
            hands: [v(-0.5, 0.98 + breath * 0.02, 0.34), v(0.5, 0.98 - breath * 0.02, 0.34)],
            feet: [v(-0.3, 0.13, 0.08), v(0.3, 0.13, -0.14)],
            toes: [0.0; 2],
            fist: 0.0,
            elbows: 0.0,
            body: Vec3::ONE,
            fists: [1.0; 2],
            paws: [1.0; 2],
            tuck: 0.0,
        },
    }
}

/// Standing about, weight even and hands down.
fn relaxed(t: f32) -> Pose {
    let breath = (t * 1.6).sine();
    Pose {
        hips: v(0.012, -0.018 + breath * 0.004, 0.0),
        lean: Vec3::ZERO,
        pelvis: Vec3::ZERO,
        chest: v(0.02 + breath * 0.012, 0.0, 0.0),
        head: v(0.03, (t * 0.37).sine() * 0.12, 0.0),
        hands: [v(-0.27, 0.83, 0.05), v(0.27, 0.83, 0.05)],
        feet: [v(-0.12, 0.08, 0.02), v(0.13, 0.08, -0.04)],
        toes: [0.0; 2],
        fist: 0.28,
        elbows: 0.0,
        body: Vec3::ONE,
        fists: [1.0; 2],
        paws: [1.0; 2],
        tuck: 0.0,
    }
}

fn steering(f: &Fighter, startled: bool, t: f32) -> Pose {
    let mut p = relaxed(t);
    let s = crate::Vec2::new(f.input.stick().dot(f.right), f.up);
    let press = if f.input.buttons != 0 { 0.02 } else { 0.0 };
    p.hands = [v(-0.12, 1.16 + s.y * 0.015, 0.36), v(0.12, 1.16 - press, 0.36)];
    p.feet = [v(-0.17, 0.08, 0.10), v(0.17, 0.08, -0.10)];
    p.fist = 0.6;
    p.head.x = 0.02;
    // Leans the way it should go, as everybody does.
    p.chest = v(0.05, s.x * 0.10, s.x * 0.05);
    p.hips.x = s.x * 0.03;
    if startled {
        p.chest.x = -0.16;
        p.head.x = 0.10;
        p.hips = v(0.0, -0.05, -0.05);
        p.hands = [v(-0.12, 1.26, 0.30), v(0.12, 1.26, 0.30)];
    }
    p
}

fn talking(t: f32) -> Pose {
    let mut p = relaxed(t);
    p.hands[1] = v(0.25 + (t * 1.9).sine() * 0.05, 1.12 + (t * 2.7).sine() * 0.06, 0.32);
    p.head = v(0.04 + (t * 3.1).sine() * 0.05, (t * 0.9).sine() * 0.08, 0.0);
    p.chest.y = -0.08;
    p.fist = 0.15;
    p
}

fn airborne(kind: Kind, vy: f32) -> Pose {
    let mut p = stance(kind, 0.0);
    let up = (vy * 5.0).clamp(-1.0, 1.0);
    if kind == Kind::Flyer {
        // Hangs from its leaves, toes down.
        p.feet = [v(-0.24, 0.2, -0.08), v(0.24, 0.27, -0.16)];
        p.toes = [0.95, 1.1];
        return p;
    }
    if kind == Kind::Robot {
        p.feet = [v(-0.3, 0.3, 0.12), v(0.3, 0.38 - up * 0.08, -0.1)];
        p.toes = [0.3, 0.6];
        return p;
    }
    p.hips.y = 0.0;
    // Going up: one knee driven high, the other leg still pointing at the ground it left, one arm
    // thrown up. Coming down: arms out for balance, legs under the body and reaching for the floor.
    let k = up * 0.5 + 0.5;
    let mix = |down: Vec3, up: Vec3| down.lerp(up, k);
    p.chest = mix(v(0.16, 0.05, 0.0), v(0.04, -0.28, 0.0));
    p.head = mix(v(0.12, 0.0, 0.0), v(-0.16, 0.15, 0.0));
    p.hands = [
        mix(v(-0.44, 1.28, 0.22), v(-0.32, 1.58, 0.36)),
        mix(v(0.44, 1.22, 0.18), v(0.38, 1.02, 0.0)),
    ];
    p.feet = [
        mix(v(-0.15, 0.30, 0.22), v(-0.12, 0.10, -0.26)),
        mix(v(0.17, 0.24, -0.16), v(0.13, 0.52, 0.26)),
    ];
    p.toes = [
        mix(v(0.25, 0.0, 0.0), v(1.0, 0.0, 0.0)).x,
        mix(v(0.6, 0.0, 0.0), v(0.45, 0.0, 0.0)).x,
    ];
    p.fist = 0.6;
    p
}

/// A moment of a jump.
#[derive(Clone, Copy)]
struct Moment {
    lean: f32,
    chest: Vec3,
    head: f32,
    hands: [Vec3; 2],
    feet: [Vec3; 2],
    toes: [f32; 2],
}

impl Moment {
    fn times(self, k: f32) -> Self {
        Self {
            lean: self.lean * k,
            chest: self.chest * k,
            head: self.head * k,
            hands: self.hands.map(|h| h * k),
            feet: self.feet.map(|h| h * k),
            toes: self.toes.map(|h| h * k),
        }
    }

    fn plus(self, o: &Self) -> Self {
        Self {
            lean: self.lean + o.lean,
            chest: self.chest + o.chest,
            head: self.head + o.head,
            hands: [self.hands[0] + o.hands[0], self.hands[1] + o.hands[1]],
            feet: [self.feet[0] + o.feet[0], self.feet[1] + o.feet[1]],
            toes: [self.toes[0] + o.toes[0], self.toes[1] + o.toes[1]],
        }
    }
}

/// Off the ground, over the top, and down. Ahead is a leap: a knee driven up and forward and the other leg
/// long behind it, then both under him, then one reaching for the ground.
const JUMP_AHEAD: [Moment; 3] = [
    Moment {
        lean: 0.26,
        chest: v(0.06, -0.34, 0.0),
        head: -0.26,
        hands: [v(-0.28, 1.54, 0.46), v(0.38, 1.00, -0.10)],
        feet: [v(-0.12, 0.12, -0.46), v(0.13, 0.62, 0.36)],
        toes: [1.1, 0.35],
    },
    Moment {
        lean: 0.20,
        chest: v(0.26, 0.0, 0.0),
        head: -0.14,
        hands: [v(-0.42, 1.28, 0.28), v(0.42, 1.20, 0.18)],
        feet: [v(-0.13, 0.50, -0.16), v(0.14, 0.56, 0.18)],
        toes: [0.9, 0.5],
    },
    Moment {
        lean: 0.06,
        chest: v(0.20, 0.18, 0.0),
        head: 0.10,
        hands: [v(-0.46, 1.32, 0.20), v(0.46, 1.26, 0.22)],
        feet: [v(-0.14, 0.16, 0.30), v(0.16, 0.34, -0.22)],
        toes: [0.1, 0.7],
    },
];

/// Back is a hop away from something he keeps his eyes on: hips first, chest folded over the knees, arms
/// left out in front, and the legs coming down ahead of him.
const JUMP_BACK: [Moment; 3] = [
    Moment {
        lean: -0.30,
        chest: v(0.34, 0.20, 0.0),
        head: 0.02,
        hands: [v(-0.32, 1.22, 0.56), v(0.36, 1.12, 0.50)],
        feet: [v(-0.13, 0.20, 0.34), v(0.15, 0.10, 0.12)],
        toes: [0.7, 1.0],
    },
    Moment {
        lean: -0.24,
        chest: v(0.52, 0.10, 0.0),
        head: -0.12,
        hands: [v(-0.46, 1.24, 0.44), v(0.48, 1.18, 0.40)],
        feet: [v(-0.14, 0.62, 0.36), v(0.15, 0.52, 0.24)],
        toes: [0.35, 0.5],
    },
    Moment {
        lean: -0.02,
        chest: v(0.30, 0.10, 0.0),
        head: 0.02,
        hands: [v(-0.44, 1.32, 0.30), v(0.46, 1.26, 0.24)],
        feet: [v(-0.15, 0.26, 0.20), v(0.17, 0.16, -0.18)],
        toes: [0.2, 0.6],
    },
];

/// A jump or a fall, with the weight thrown the way it drifts.
fn jumping(f: &Fighter, frame: f32) -> (Pose, f32, Vec3) {
    let mut p = airborne(like(f.kind), f.vel.y);
    let (along, side) = (flat(f.vel).dot(f.facing) / 0.12, flat(f.vel).dot(f.right()) / 0.12);
    p.lean = v(along.clamp(-1.0, 1.4) * 0.16, 0.0, side.clamp(-1.0, 1.0) * 0.14);
    p.head.x -= p.lean.x * 0.6;
    if like(f.kind) != Kind::Third {
        return (p, 0.25, Vec3::ZERO);
    }
    if f.hop != 0 && f.flip == 0 && !f.fast_fall {
        // How much of the way up is left, and of the way down is done.
        let up = (f.vel.y / f.stats().full_hop).clamp(-1.0, 1.0);
        let (rise, top, fall) = (smooth(up - 0.25, 0.6), 1.0 - smooth(up.abs(), 0.55), smooth(-up - 0.2, 0.6));
        let q = if f.hop > 0 { JUMP_AHEAD } else { JUMP_BACK };
        let mut to = q[0].times(rise);
        to = to.plus(&q[1].times(top)).plus(&q[2].times(fall));
        // The three of them never add up to quite one.
        let all = (rise + top + fall).max(0.01);
        let q = to.times(1.0 / all);
        p.lean.x = q.lean;
        p.chest = q.chest;
        p.head = v(q.head, 0.0, 0.0);
        (p.hands, p.feet, p.toes) = (q.hands, q.feet, q.toes);
        p.pelvis = v(0.0, q.chest.y * -0.35, 0.0);
        return (p, if frame < 4.0 { 0.4 } else { 0.24 }, Vec3::ZERO);
    }
    if f.fast_fall {
        // Straight as a post, arms left behind.
        p.chest = v(0.05, 0.0, 0.0);
        p.head.x = 0.25;
        p.hands = [v(-0.40, 1.72, -0.06), v(0.42, 1.66, -0.12)];
        p.feet = [v(-0.10, 0.12, 0.08), v(0.12, 0.20, -0.08)];
        p.toes = [0.5, 0.7];
        return (p, 0.35, Vec3::ZERO);
    }
    let turn = frame / 22.0;
    if f.flip != 0 && turn < 1.0 {
        // Quick over the top, slower as it opens out again.
        let k = 1.0 - (1.0 - turn) * (1.0 - turn);
        let tuck = (turn * PI).sine();
        let mut q = p;
        q.chest = v(0.75, 0.0, 0.0);
        q.head = v(0.4, 0.0, 0.0);
        q.hands = [v(-0.24, 0.92, 0.36), v(0.24, 0.92, 0.36)];
        q.feet = [v(-0.12, 0.62, 0.20), v(0.12, 0.56, 0.16)];
        q.toes = [0.6, 0.6];
        q.fist = 0.6;
        return (p.lerp(&q, tuck), 0.5, v(k * TAU * f.flip as f32, 0.0, 0.0));
    }
    (p, 0.22, Vec3::ZERO)
}

/// The third's hip joints above the ground, and how far an ankle can be from them.
pub const HIP: f32 = 1.024;
pub const LEG: f32 = 0.942;
/// From the ankle: down to the sole, forward to the ball of the foot, back to the heel.
pub const SOLE: f32 = 0.078;
pub const BALL: f32 = 0.138;
pub const HEEL: f32 = 0.06;
/// The same for a robot: its hips, and how far ahead of the ankle it pushes off.
const SHELL: f32 = 0.95;
const SPIKE: f32 = 0.30;

/// How someone moves at one speed.
#[derive(Clone, Copy)]
struct Gait {
    /// Metres a second.
    speed: f32,
    /// Metres covered by a left and a right step together.
    long: f32,
    /// The share of that time each foot is on the ground. Under a half there is a moment of flight.
    ground: f32,
    /// How much of the time on the ground is in front of the hips.
    front: f32,
    lean: f32,
    drop: f32,
    /// Rise and fall. Walking is highest over the standing leg, running is lowest there.
    bob: f32,
    /// Arm swing in radians, and the bend of the elbow.
    arms: f32,
    elbow: f32,
    /// 0 walking, 1 sprinting: how high the heel kicks and the knee drives.
    drive: f32,
}

#[rustfmt::skip]
const GAITS: [Gait; 5] = [
    Gait { speed: 0.6,  long: 0.85, ground: 0.64, front: 0.48, lean: 0.01, drop: 0.02, bob: -0.010, arms: 0.22, elbow: 0.30, drive: 0.0 },
    Gait { speed: 1.6,  long: 1.40, ground: 0.60, front: 0.47, lean: 0.03, drop: 0.03, bob: -0.018, arms: 0.42, elbow: 0.40, drive: 0.0 },
    Gait { speed: 3.2,  long: 2.20, ground: 0.38, front: 0.44, lean: 0.10, drop: 0.07, bob: 0.030, arms: 0.62, elbow: 1.35, drive: 0.4 },
    Gait { speed: 6.0,  long: 3.20, ground: 0.27, front: 0.42, lean: 0.17, drop: 0.08, bob: 0.045, arms: 0.80, elbow: 1.55, drive: 0.75 },
    Gait { speed: 13.5, long: 4.90, ground: 0.19, front: 0.38, lean: 0.33, drop: 0.11, bob: 0.055, arms: 1.05, elbow: 1.60, drive: 1.0 },
];

fn gait(speed: f32) -> Gait {
    let i = GAITS.iter().rposition(|g| g.speed <= speed).unwrap_or(0).min(GAITS.len() - 2);
    let (a, b) = (GAITS[i], GAITS[i + 1]);
    let k = ((speed - a.speed) / (b.speed - a.speed)).clamp(0.0, 1.0);
    let f = |a: f32, b: f32| a + (b - a) * k;
    Gait {
        speed,
        long: f(a.long, b.long),
        ground: f(a.ground, b.ground),
        front: f(a.front, b.front),
        lean: f(a.lean, b.lean),
        drop: f(a.drop, b.drop),
        bob: f(a.bob, b.bob),
        arms: f(a.arms, b.arms),
        elbow: f(a.elbow, b.elbow),
        drive: f(a.drive, b.drive),
    }
}

/// How far the phase goes per metre. A whole turn is a left and a right step; the left foot comes
/// down at zero, the right half way.
pub fn pace(kind: Kind, speed: f32) -> f32 {
    if kind == Kind::Ball {
        pace(Kind::Third, speed / ball::STEP) / ball::STEP
    } else if kind == Kind::Third {
        TAU / gait(speed).long
    } else {
        TAU / tread(speed).0
    }
}

/// Where in a stride a dash begins: the right foot is just leaving the ground.
pub fn push_off(speed: f32) -> f32 {
    (gait(speed).ground + 0.46) * TAU
}

/// A smooth line through points given as (time, value), with the slope at both ends.
fn curve(p: &[(f32, f32)], ends: (f32, f32), t: f32) -> f32 {
    let i = p.iter().rposition(|q| q.0 <= t).unwrap_or(0).min(p.len() - 2);
    let slope = |i: usize| match i {
        0 => ends.0,
        i if i == p.len() - 1 => ends.1,
        i => (p[i + 1].1 - p[i - 1].1) / (p[i + 1].0 - p[i - 1].0),
    };
    let w = p[i + 1].0 - p[i].0;
    let k = (t - p[i].0) / w;
    let (k2, k3) = (k * k, k * k * k);
    p[i].1 * (2.0 * k3 - 3.0 * k2 + 1.0)
        + slope(i) * w * (k3 - 2.0 * k2 + k)
        + p[i + 1].1 * (3.0 * k2 - 2.0 * k3)
        + slope(i + 1) * w * (k3 - k2)
}

/// The ankle (up, forward) and the pitch of a foot on the ground, `u` of the way through a stride.
/// It rolls over the heel, then flat, then over the ball, without sliding.
fn planted(g: &Gait, u: f32) -> (f32, f32, f32) {
    let k = u / g.ground;
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let strike = -0.30 * (1.0 - g.drive * 0.75);
    let pitch = strike * (1.0 - ease(k / 0.22)) + (0.75 + 0.3 * g.drive) * ease((k - 0.48) / 0.52).power(1.3);
    let flat = g.long * (g.ground * g.front - u);
    let (s, c) = pitch.both();
    if pitch > 0.0 {
        (BALL * s + SOLE * c, flat + BALL - BALL * c + SOLE * s, pitch)
    } else {
        (-HEEL * s + SOLE * c, flat - HEEL + HEEL * c + SOLE * s, pitch)
    }
}

/// The same for a foot in the air.
fn swung(g: &Gait, u: f32) -> (f32, f32, f32) {
    let t = (u - g.ground) / (1.0 - g.ground);
    let (off, on) = (planted(g, g.ground), planted(g, 0.0));
    let mix = |a: f32, b: f32| a + (b - a) * g.drive;
    let back = -g.long * (1.0 - g.ground);
    let up = [
        (0.0, off.0),
        (0.30, mix(0.21, 0.66)),
        (0.58, mix(0.125, 0.56)),
        (0.84, mix(0.14, 0.27)),
        (1.0, on.0),
    ];
    let ahead = [
        (0.0, off.1),
        (0.30, mix(-0.27, -0.50)),
        (0.58, mix(0.08, 0.13)),
        (0.84, mix(0.36, 0.56)),
        (1.0, on.1),
    ];
    let pitch = [
        (0.0, off.2),
        (0.30, mix(0.62, 1.45)),
        (0.58, mix(0.05, 0.55)),
        (0.84, mix(-0.26, -0.02)),
        (1.0, on.2),
    ];
    (
        curve(&up, (mix(0.4, 1.4), mix(-0.3, -0.9)), t),
        curve(&ahead, (back * 0.5, back * 0.3), t),
        curve(&pitch, (0.4, 0.0), t),
    )
}

/// Feet are tilted with the body around the hips. Undo that, so they stay on the real ground.
fn keep_feet(p: &mut Pose, hip: f32) {
    let (s, c) = p.lean.x.both();
    for i in 0..2 {
        let (y, z) = (p.feet[i].y - hip, p.feet[i].z);
        p.feet[i].y = hip + y * c + z * s;
        p.feet[i].z = z * c - y * s;
        p.toes[i] -= p.lean.x;
    }
}

/// The same for whichever foot is standing: the one that kicks goes with the body.
fn stand(p: &mut Pose) {
    let mut flat = *p;
    keep_feet(&mut flat, HIP);
    for i in 0..2 {
        let k = 1.0 - smooth(p.feet[i].y - 0.12, 0.16);
        p.feet[i] = p.feet[i].lerp(flat.feet[i], k);
        p.toes[i] += (flat.toes[i] - p.toes[i]) * k;
    }
}

/// From 0 to 1 in `long`, starting and ending gently.
pub fn smooth(at: f32, long: f32) -> f32 {
    let k = (at / long).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Frames of a roll spent going head over heels.
pub const TURN: f32 = 11.0;

/// Over the shoulders along the floor: a crouch, once round as a ball that lies on the floor, and
/// up out of a crouch. `way` is (forward, 0, right).
fn rolling(rest: &Pose, frame: f32, start: f32, way: Vec3) -> (Pose, Vec3) {
    // The middle of a tucked body, from the hips, and how far it is from there to the floor.
    const MIDDLE: Vec3 = v(0.0, 0.17, 0.12);
    const BALL: f32 = 0.42;
    let k = ((frame - start) / TURN).clamp(0.0, 1.0);
    let mut p = *rest;
    p.lean = Vec3::ZERO;
    p.pelvis = Vec3::ZERO;
    p.elbows = 0.5;
    if k >= 1.0 {
        // Out of it into the same low skid every time, one hand on the floor, and then up.
        let out = frame - start - TURN;
        let up = smooth(out - 7.0, 9.0);
        let low = 1.0 - up;
        p.hips = v(0.0, rest.hips.y * up - 0.40 * low, rest.hips.z * up + 0.02 * low);
        p.lean = rest.lean * up + v(0.30, 0.0, 0.0) * low;
        p.chest = rest.chest * up + v(0.55, -0.30, 0.0) * low;
        p.head = rest.head * up + v(-0.60, 0.25, 0.0) * low;
        // The front knee over its foot, and the other leg long behind.
        let feet = [v(-0.17, 0.09, 0.36), v(0.20, 0.12, -0.62)];
        let hands = [v(-0.30, 0.10, 0.62), v(0.40, 0.92, 0.10)];
        for i in 0..2 {
            p.feet[i] = feet[i].lerp(rest.feet[i], up);
            p.hands[i] = hands[i].lerp(rest.hands[i], up);
            p.toes[i] = rest.toes[i] * up + if i == 1 { 0.7 * low } else { 0.0 };
        }
        if up < 1.0 {
            keep_feet(&mut p, HIP);
        }
        return (p, Vec3::ZERO);
    }
    let turn = way * (k * TAU);
    let (to, back) = (tilt(turn), tilt(turn).inverse());
    // Rounder in the middle of it than going in and coming out.
    let tuck = (k * PI).sine();
    p.chest = v(0.95 + 0.45 * tuck, 0.0, 0.0);
    p.head = v(0.55 + 0.35 * tuck, 0.0, 0.0);
    p.hips = v(0.0, BALL - HIP, MIDDLE.z) - model(to * model(MIDDLE));
    p.toes = [0.35 * tuck; 2];
    p.fist = 0.4;
    // Hands and feet stay with the ball. They are given for an upright body, and turned about its hips.
    let hold = |p: &mut Pose| {
        let by = v(0.0, HIP, 0.0) + model(back * model(p.hips));
        p.feet = [-0.10, 0.10].map(|x| by + v(x, -0.15 + 0.03 * tuck, 0.20 + 0.06 * tuck));
        p.hands = [-0.19, 0.19].map(|x| by + v(x, 0.02 + 0.08 * tuck, 0.46));
    };
    hold(&mut p);
    // Nobody is quite a ball. Whatever is lowest lies on the floor.
    p.hips.y -= lowest(&p, turn);
    hold(&mut p);
    (p, turn)
}

/// How high the lowest part of him is.
fn lowest(p: &Pose, spin: Vec3) -> f32 {
    let (bones, hips) = skeleton(Kind::Third);
    let mut out = [Posed::REST; BONES];
    solve(
        bones,
        hips,
        p,
        &Extra {
            spin,
            ..Default::default()
        },
        &mut out[..bones.len()],
    );
    let at = |s: Spot| {
        let b = out[s.bone() as usize];
        (b.pos + b.turn * model(s.offset()) * b.size).y
    };
    hurtboxes(Kind::Third)
        .iter()
        .map(|h| at(h.a).min(at(h.b)) - h.radius * 0.8)
        .fold(f32::MAX, f32::min)
}

/// Walking, running and sprinting for people. `burst` is 1 at the very start of a dash.
fn travel(speed: f32, phase: f32, burst: f32) -> Pose {
    let g = gait(speed);
    let mut p = stance(Kind::Third, 0.0);
    let left = (phase / TAU).rem_euclid(1.0);
    let wave = |x: f32| (x * TAU).cosine();
    // Hips lead with the forward leg and the shoulders answer.
    // The legs are furthest apart as a foot comes down in a walk, but in a run it is as one leaves the
    // ground, well before that. The arms and shoulders are furthest out at the same moment.
    let lead = 0.04 + 0.20 * g.drive;
    let reach = wave(left + lead);
    let hips = (0.13 + 0.12 * g.drive) * reach;
    let shoulders = -(0.10 + 0.24 * g.drive) * reach;
    let over = wave(left - g.ground * 0.5);
    let roll = 0.055 * over;
    p.chest = v(
        0.03 + 0.10 * g.drive + burst * 0.26,
        (shoulders - hips) * (1.0 - 0.5 * burst) / 0.65,
        -roll * 1.3,
    );
    p.pelvis = v(0.05 * g.drive, hips - p.chest.y * 0.35, roll);
    p.lean = v(g.lean + burst * 0.40, 0.0, 0.0);
    p.head = v(-(p.lean.x + p.chest.x) * 0.8, -shoulders, 0.0);
    p.hips = v(
        -0.022 * over * (1.0 - 0.6 * g.drive),
        -g.drop - burst * 0.20 - g.bob * wave((left - g.ground * 0.5) * 2.0),
        0.0,
    );
    for i in 0..2 {
        let side = if i == 0 { -1.0 } else { 1.0 };
        let u = (left + i as f32 * 0.5).fract();
        let down = u < g.ground;
        let (up, ahead, pitch) = if down { planted(&g, u) } else { swung(&g, u) };
        p.feet[i] = v(side * (0.095 - 0.035 * g.drive), up, ahead);
        p.toes[i] = pitch;
        if down {
            // Never higher than the standing leg can hold.
            let most = up + (LEG * LEG - ahead * ahead).max(0.1).sqrt() - HIP;
            p.hips.y = p.hips.y.min(most);
        }
        // From the shoulder, opposite the leg. The elbow closes in front and opens behind.
        let swing = -wave(u + lead);
        // Setting off they pump, the elbows bent all the way: a straight arm behind him would only flap.
        let arm = g.arms * (swing * 0.78 - 0.16 * g.drive) * (1.0 - 0.15 * burst) - burst * 0.06;
        // Walking, the arm all but straightens on its way back.
        let bend = g.elbow * (1.0 - 0.10 * burst) * (1.0 + (0.55 * swing - 0.25) * (1.0 - g.drive));
        let elbow = (arm + bend + 0.32 * swing * g.drive).min(2.5 - 0.5 * burst);
        p.hands[i] = v(
            side * (0.27 - 0.10 * g.drive * swing.max(0.0)),
            1.5 - 0.279 * arm.cosine() - 0.288 * elbow.cosine(),
            0.279 * arm.sine() + 0.288 * elbow.sine(),
        );
    }
    // All that was from the shoulders of somebody upright. His are where his chest is.
    let upright = Pose {
        hands: p.hands.map(|h| model(h) - v(0.0, HIP, 0.0)),
        ..p
    };
    p.hands = upright.let_go().hands;
    p.elbows = 1.0;
    p.fist = 0.35 + 0.5 * g.drive;
    keep_feet(&mut p, HIP);
    p
}

/// Metres in a robot's stride, left and right, and the share of it a foot spends on the ground.
fn tread(speed: f32) -> (f32, f32) {
    let fast = ((speed - 0.6) / 9.0).clamp(0.0, 1.0);
    let long = 1.05 + 2.6 * fast.power(0.75);
    // Its legs are short, so the faster it goes the more of the stride is in the air.
    (long, (0.84 / long).min(0.62))
}

/// A robot on its spiked feet: heavy steps that stay where they are put, the shell rocking over
/// the leg that carries it.
fn stride(kind: Kind, speed: f32, phase: f32) -> Pose {
    let mut p = stance(kind, 0.0);
    let (long, ground) = tread(speed);
    let fast = ((speed - 0.6) / 9.0).clamp(0.0, 1.0);
    let sole = p.feet[0].y;
    let left = (phase / TAU).rem_euclid(1.0);
    let wave = |x: f32| (x * TAU).cosine();
    let over = wave(left - ground * 0.5);
    let step = wave((left - ground * 0.5) * 2.0);
    p.lean = v(0.04 + 0.26 * fast, 0.0, 0.0);
    p.pelvis = v(0.0, 0.10 * wave(left), 0.07 * over);
    // It nods as each foot lands.
    p.chest = v(0.03 + 0.05 * step, 0.08 * wave(left), 0.03 * over);
    p.hips = v(-0.05 * over * (1.0 - 0.5 * fast), -0.11 - 0.03 * step, 0.0);
    for i in 0..2 {
        let side = if i == 0 { -1.0 } else { 1.0 };
        let u = (left + i as f32 * 0.5).fract();
        let push = 0.32 + 0.14 * fast;
        let planted = |u: f32| {
            let k = ((u / ground - 0.6) / 0.4).clamp(0.0, 1.0);
            let pitch = push * k * k * (3.0 - 2.0 * k);
            let (s, c) = pitch.both();
            let z = long * (ground * 0.5 - u);
            (SPIKE * s + sole * c, z + SPIKE - SPIKE * c + sole * s, pitch)
        };
        let (up, ahead, pitch) = if u < ground {
            planted(u)
        } else {
            let k = (u - ground) / (1.0 - ground);
            let (off, on) = (planted(ground), planted(0.0));
            let back = -long * (1.0 - ground);
            (
                curve(
                    &[(0.0, off.0), (0.45, 0.36 + 0.18 * fast), (0.8, 0.27), (1.0, on.0)],
                    (0.5, -0.9),
                    k,
                ),
                curve(
                    &[(0.0, off.1), (0.45, -0.02), (0.8, 0.40), (1.0, on.1)],
                    (back * 0.4, back * 0.4),
                    k,
                ),
                // Toes hang as the foot lifts, then point where it will land.
                curve(&[(0.0, off.2), (0.3, 0.75), (0.75, -0.05), (1.0, on.2)], (0.6, 0.0), k),
            )
        };
        p.feet[i] = v(side * (0.25 - 0.05 * fast), up, ahead);
        p.toes[i] = pitch;
    }
    keep_feet(&mut p, SHELL);
    p
}

/// An attack out of a run. The front foot comes down and stays where it is, and the weight goes over it:
/// down and back, through, on past the mark, and up again with a step.
fn dash_attack(f: &Fighter, d: &MoveData, t: f32) -> Goal {
    let frame = f.frame as f32;
    let rest = stance(f.kind, t);
    let (at, grip) = d.plant.unwrap_or((d.hits[0].frames.0, 1.0));
    // How far he still slides: so far in front the foot is when it lands, and he comes up to it.
    let speed = flat(f.vel).dot(f.facing).max(0.0);
    let ahead = (speed * speed / (2.0 * f.stats().traction * grip)).min(0.75);
    let (mut coil, mut hit, mut up) = (rest, rest, rest);
    let mut past;
    if f.kind == Kind::Third {
        // A fist from the hip, with the whole back behind it, that ends up high.
        coil.hips = v(0.0, -0.26, -0.06);
        coil.lean.x = 0.34;
        coil.chest = v(0.30, 0.95, 0.0);
        coil.head = v(-0.35, -0.55, 0.0);
        coil.hands = [v(-0.12, 1.22, 0.44), v(0.34, 1.00, -0.12)];
        coil.feet = [v(-0.12, 0.30, 0.30), v(0.15, 0.14, -0.50)];
        coil.toes = [-0.2, 0.9];
        hit.hips = v(0.0, -0.30, 0.16);
        hit.lean.x = 0.30;
        hit.chest = v(0.28, -0.85, 0.10);
        hit.head = v(-0.35, 0.45, 0.0);
        hit.hands = [v(-0.26, 1.16, 0.00), v(0.02, 1.26, 0.86)];
        hit.feet = [v(-0.12, 0.08, 0.18 + ahead), v(0.17, 0.10, -0.52)];
        hit.toes = [0.0, 1.0];
        hit.fists = [1.0, 1.25];
        past = hit;
        past.hips = v(0.0, -0.20, 0.16);
        past.lean.x = 0.16;
        past.chest = v(0.12, -1.10, 0.05);
        past.hands = [v(-0.26, 1.14, 0.02), v(-0.16, 1.62, 0.62)];
        past.feet[1] = v(0.17, 0.10, -0.46);
        past.fists = [1.0; 2];
        up.hips = v(0.0, -0.15, 0.04);
        up.chest = v(0.22, -0.25, 0.0);
        up.hands[1] = v(0.18, 1.30, 0.34);
        up.feet = [v(-0.13, 0.08, 0.22), v(0.20, 0.24, -0.30)];
        up.toes = [0.0, 0.5];
    } else {
        // Stamps one foot down and swings the other up under them, the shell thrown back against it.
        coil.hips = v(0.0, -0.20, 0.0);
        coil.lean.x = 0.36;
        coil.feet = [v(-0.24, 0.34, 0.34), v(0.26, 0.36, -0.52)];
        coil.toes = [-0.2, 0.8];
        hit.hips = v(0.0, -0.14, 0.02);
        hit.lean.x = -0.16;
        hit.feet = [v(-0.22, 0.13, 0.02 + ahead), v(0.05, 0.50, 0.72)];
        hit.toes = [0.0, -0.3];
        hit.paws = [1.0, 1.2];
        past = hit;
        past.hips.y = -0.04;
        past.lean.x = -0.36;
        past.feet[1] = v(0.06, 0.98, 0.60);
        past.paws = [1.0; 2];
        // And down again with a stamp.
        up.hips.y = -0.17;
        up.lean.x = 0.10;
        up.feet = [v(-0.28, 0.13, -0.06), v(0.28, 0.15, 0.24)];
    }
    let (at, gone) = (at as f32, d.hits.iter().map(|h| h.frames.1).max().unwrap_or(16) as f32);
    let end = d.iasa as f32;
    let (pose, rate) = if frame < at - 1.0 {
        (coil, 0.62)
    } else if frame < at + 3.0 {
        (hit, 0.85)
    } else if frame <= gone + 1.0 {
        // What he struck with goes on, slower and slower.
        let k = (frame - at - 3.0) / (gone - at - 2.0);
        (hit.lerp(&past, 1.0 - (1.0 - k) * (1.0 - k)), 0.7)
    } else {
        let k = smooth(frame - gone - 1.0, end - gone - 1.0);
        let (a, b, k) = if k < 0.5 {
            (&past, &up, k * 2.0)
        } else {
            (&up, &rest, k * 2.0 - 1.0)
        };
        (a.lerp(b, k), 0.5)
    };
    let mut pose = pose;
    if f.kind == Kind::Third {
        stand(&mut pose);
    }
    Goal {
        pose,
        rate,
        spin: Vec3::ZERO,
    }
}

/// Down onto his hands, the legs thrown open over them and once round like a rotor, and on over onto his feet.
/// It turns about his hips, so upside down a hand held high is on the floor.
fn handstand(f: &Fighter, d: &MoveData, t: f32) -> Goal {
    let (frame, rest) = (f.frame as f32, stance(f.kind, t));
    let (at, gone) = (d.hits[0].frames.0 as f32, d.hits[d.hits.len() - 1].frames.1 as f32);
    let end = d.iasa as f32;
    let mut tuck = rest;
    // The arms give as they take his weight, then push.
    tuck.hips = v(0.0, -0.14, 0.0);
    tuck.chest = v(0.30, 0.0, 0.0);
    tuck.head = v(-0.30, 0.0, 0.0);
    tuck.hands = [v(-0.22, 1.95, 0.10), v(0.22, 1.95, 0.10)];
    tuck.feet = [v(-0.11, 0.52, 0.26), v(0.12, 0.44, 0.10)];
    tuck.toes = [0.6; 2];
    tuck.fist = 0.0;
    let mut open = tuck;
    open.hips = v(0.0, 0.03, 0.0);
    open.chest = v(-0.06, 0.0, 0.0);
    open.head = v(-0.45, 0.0, 0.0);
    open.hands = [v(-0.24, 1.97, 0.02), v(0.24, 1.97, 0.02)];
    open.feet = [v(-0.08, 0.32, 0.64), v(0.08, 0.32, -0.64)];
    open.toes = [0.9; 2];
    // Coming over, knees in, and then a foot reaches for the floor.
    let mut over = rest;
    over.hips = v(0.0, -0.05, 0.0);
    over.chest = v(0.34, 0.1, 0.0);
    over.hands = [v(-0.30, 1.40, 0.36), v(0.34, 1.30, 0.32)];
    over.feet = [v(-0.12, 0.34, 0.24), v(0.16, 0.30, -0.02)];
    over.toes = [0.4; 2];
    let mut low = rest;
    low.hips.y = -0.20;
    low.chest.x = 0.30;
    let (pose, rate) = if frame < at - 1.0 {
        (tuck, 0.55)
    } else if frame <= gone + 1.0 {
        (open, 0.75)
    } else {
        let k = (frame - gone - 1.0) / (end - gone - 1.0);
        match k {
            ..0.5 => (over, 0.5),
            ..0.8 => (low, 0.5),
            _ => (rest, 0.4),
        }
    };
    let down = smooth(frame, at - 0.5) + smooth(frame - gone, (end - gone) * 0.7);
    // Half round when it hits again, so both times a foot is right in front of him and one right behind.
    let round = smooth(frame - at + 1.0, 2.0 * (d.hits[d.hits.len() - 1].frames.0 as f32 - at + 1.0));
    Goal {
        pose,
        rate,
        spin: v(down * PI, round * TAU, 0.0),
    }
}

/// What every blow has, for those that do not say so themselves: hips that turn with the shoulders, and
/// something to come from, which is a little of the other way.
fn gather(base: &Pose, wind: &mut Pose, hit: &mut Pose) {
    let plain = *wind == *base;
    if hit.pelvis == base.pelvis {
        hit.pelvis.y = (hit.chest.y - base.chest.y) * 0.32;
    }
    if plain {
        wind.chest -= (hit.chest - base.chest) * v(0.5, 0.5, 0.5);
        wind.hips -= (hit.hips - base.hips) * 0.5;
        wind.hips.y -= 0.05;
        for i in 0..2 {
            let (hand, foot) = (hit.hands[i] - base.hands[i], hit.feet[i] - base.feet[i]);
            if hand.length() > 0.25 {
                wind.hands[i] -= hand * 0.28;
            }
            if foot.length() > 0.3 {
                // A knee comes up before a foot goes out.
                wind.feet[i] += foot * 0.3 + v(0.0, 0.16, -0.14);
                wind.toes[i] = 0.7;
            }
        }
    }
    if wind.pelvis == base.pelvis {
        wind.pelvis.y = (wind.chest.y - base.chest.y) * 0.32;
    }
}

/// After it has landed the blow goes on, slower and slower, `k` of the way to where it is spent. It has gone
/// across the body and down by then, and the rest of him has been pulled along.
fn through(base: &Pose, wind: &Pose, hit: &Pose, k: f32, third: bool) -> Pose {
    let k = 1.0 - (1.0 - k) * (1.0 - k);
    let mut p = *hit;
    let turned = hit.chest - wind.chest;
    p.chest += turned * v(0.12, 0.20, 0.12) * k;
    p.pelvis.y += turned.y * 0.10 * k;
    p.lean.x += (hit.lean.x - wind.lean.x) * 0.10 * k;
    p.hips += (hit.hips - wind.hips) * v(0.15, 0.0, 0.15) * k;
    if !third {
        return p;
    }
    p.hips.y -= 0.03 * k;
    let side = -turned.y.clamp(-1.0, 1.0);
    for i in 0..2 {
        if (hit.hands[i] - base.hands[i]).length() > 0.25 {
            p.hands[i] += v(-0.16 * side, -0.11, -0.10) * k;
        } else {
            p.hands[i].y -= 0.05 * k;
        }
        if (hit.feet[i] - base.feet[i]).length() > 0.3 && hit.feet[i].y > 0.15 {
            p.feet[i] += v(-0.05 * side, -0.12, -0.08) * k;
        }
    }
    p
}

/// Between the end of a blow and standing again: low, the arms still down where it left them, and a leg that
/// kicked folded at the knee.
fn settling(base: &Pose, hit: &Pose, grounded: bool) -> Pose {
    let mut p = base.lerp(hit, 0.12);
    if !grounded {
        return p;
    }
    p.hips.y = base.hips.y - 0.075;
    p.chest.x = base.chest.x + 0.10;
    // A little past the middle, the way it was thrown.
    p.chest.y = base.chest.y + (hit.chest.y - base.chest.y) * 0.22;
    for i in 0..2 {
        let far = (hit.hands[i] - base.hands[i]).length().min(1.0);
        p.hands[i] = base.hands[i].lerp(hit.hands[i], 0.22) - v(0.0, 0.08 * far, 0.0);
        if (hit.feet[i] - base.feet[i]).length() > 0.3 && hit.feet[i].y > 0.15 {
            p.feet[i] = base.feet[i].lerp(hit.feet[i], 0.35);
            p.feet[i].y = p.feet[i].y.max(0.30);
            p.toes[i] = 0.55;
        }
    }
    p
}

/// Where a blow is spent, for the moves that end somewhere of their own: across, down, folded or thrown open.
/// The rest go a little further the way they went.
fn spent(kind: Kind, m: Move, hit: &Pose) -> Option<Pose> {
    use Move::*;
    let mut p = *hit;
    if kind != Kind::Third {
        match m {
            Jab1 | Jab2 | Jab3 => {
                let i = usize::from(m != Jab1);
                p.feet[i] = v(hit.feet[i].x * 1.8, hit.feet[i].y - 0.26, 0.44);
                p.chest = v(0.05, hit.chest.y * 1.2, 0.0);
            }
            ForwardTilt => {
                p.feet[1] = v(0.10, 0.52, 0.62);
                p.lean.x = -0.04;
                p.hips.y = -0.08;
            }
            ForwardSmash => {
                p.lean.x = -1.12;
                p.hips = v(0.0, 0.05, 0.18);
                p.toes = [1.25; 2];
            }
            _ => return None,
        }
        return Some(p);
    }
    match m {
        Jab1 => {
            p.hands[0] = v(-0.11, 1.38, 0.62);
            p.chest = v(0.13, 0.46, 0.0);
        }
        Jab2 => {
            p.hands[1] = v(-0.10, 1.36, 0.68);
            p.chest = v(0.24, -0.78, 0.0);
            p.hips.z = 0.10;
        }
        Jab3 | Fair => {
            // The arms are flung apart by it.
            p.hands = [v(-0.30, 1.10, 0.72), v(0.30, 1.06, 0.72)];
            p.chest.x = 0.48;
            p.head.x = -0.22;
            if m == Fair {
                p.feet = [v(-0.13, 0.42, 0.06), v(0.15, 0.34, -0.10)];
            } else {
                p.hips = v(0.0, -0.17, 0.13);
            }
        }
        ForwardTilt => {
            // The knee stays up while the foot is already coming home.
            p.feet[1] = v(0.08, 0.74, 0.50);
            p.toes[1] = 0.75;
            p.lean = v(-0.12, 0.0, -0.08);
            p.chest = v(0.24, 0.05, 0.0);
            p.hands = [v(-0.18, 1.32, 0.40), v(0.34, 1.18, 0.14)];
        }
        DownTilt => {
            // On across the floor, and the shoulders after it.
            p.feet[1] = v(-0.20, 0.14, 0.76);
            p.chest = v(0.42, -0.06, 0.0);
            p.hips.y = -0.44;
            p.hands = [v(-0.28, 0.98, 0.28), v(0.32, 0.92, 0.30)];
        }
        DownSmash => {
            p.feet[1] = v(0.14, 0.13, 0.64);
            p.hips.y = -0.44;
            p.chest = v(0.34, -0.30, 0.0);
            p.hands = [v(-0.34, 0.96, 0.24), v(0.36, 0.94, 0.14)];
        }
        ForwardSmash => {
            // All the way round behind the fist, which ends low across him, the back heel up.
            p.hands = [v(-0.18, 1.10, 0.36), v(-0.18, 1.04, 0.94)];
            p.chest = v(0.46, -1.38, 0.06);
            p.head = v(-0.36, 1.00, 0.0);
            p.hips = v(0.0, -0.36, 0.40);
            p.feet[1] = v(0.20, 0.09, -0.40);
            p.toes[1] = 0.95;
            p.fists[1] = 1.0;
        }
        UpSmash => {
            p.hands = [v(-0.20, 1.16, 0.26), v(-0.04, 1.72, 0.46)];
            p.chest = v(-0.30, -0.78, 0.0);
            p.hips = v(0.0, 0.0, 0.12);
            p.feet = [v(-0.13, 0.08, 0.16), v(0.17, 0.09, -0.26)];
            p.toes = [0.0, 0.7];
        }
        Nair => {
            p.feet = [v(-0.08, 0.50, 0.62), v(0.15, 0.38, -0.16)];
            p.lean.x = -0.10;
            p.hands = [v(-0.34, 1.34, 0.30), v(0.36, 1.22, 0.20)];
        }
        Bair => {
            p.feet = [v(-0.10, 0.24, -0.52), v(0.13, 0.50, 0.06)];
            p.lean.x = 0.50;
            p.chest = v(0.18, 0.24, 0.0);
            p.head = v(-0.16, 0.45, 0.0);
        }
        Uair => {
            p.feet = [v(-0.11, 0.36, 0.26), v(0.13, 0.46, 0.22)];
            p.chest.x = 0.35;
            p.hands = [v(-0.36, 1.16, 0.28), v(0.36, 1.14, 0.26)];
        }
        Dair => {
            p.feet = [v(-0.09, 0.26, 0.16), v(0.11, 0.34, 0.04)];
            p.hands = [v(-0.48, 1.42, 0.16), v(0.48, 1.42, 0.16)];
            p.chest.x = 0.26;
        }
        Bolt => {
            // It kicks.
            p.hands[1] = v(0.22, 1.56, 0.58);
            p.chest = v(-0.06, -0.12, 0.0);
            p.hips.z = -0.05;
            p.head.x = -0.10;
        }
        _ => return None,
    }
    p.pelvis.y = (p.chest.y - 0.42) * 0.30;
    Some(p)
}

fn attack(f: &Fighter, m: Move, d: &MoveData, t: f32) -> Goal {
    if m == Move::DashAttack {
        return dash_attack(f, d, t);
    }
    if m == Move::UpTilt && f.kind == Kind::Third {
        return handstand(f, d, t);
    }
    let (frame, kind) = (f.frame as f32, like(f.kind));
    let base = if f.grounded { stance(kind, t) } else { airborne(kind, f.vel.y) };
    let (mut wind, mut hit) = (base, base);
    let mut spin = Vec3::ZERO;
    let first = d.hits.first().map_or(12, |h| h.frames.0) as f32;
    let last = d.hits.iter().map(|h| h.frames.1).max().unwrap_or(18) as f32;
    // Eased turn that starts with the swing and is finished shortly after it lands.
    let turn = |from: f32, to: f32| {
        let k = ((frame - from) / (to - from)).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k) * TAU
    };

    if kind != Kind::Third {
        use Move::*;
        match m {
            // *stab* *stab*
            Jab1 | Jab2 | Jab3 => {
                let i = if m == Jab1 { 0 } else { 1 };
                let side = if i == 0 { -1.0 } else { 1.0 };
                wind.feet[i] = v(side * 0.24, 0.42, -0.3);
                wind.toes[i] = 0.5;
                wind.chest.x = 0.12;
                hit.feet[i] = v(side * 0.1, if i == 0 { 0.78 } else { 0.93 }, 0.6);
                hit.chest = v(-0.14, side * -0.25, 0.0);
                hit.hips.z = 0.12;
            }
            ForwardTilt => {
                wind.feet[1] = v(0.24, 0.5, -0.32);
                wind.hips = v(0.0, -0.14, -0.1);
                hit.feet[1] = v(0.02, 0.85, 0.72);
                hit.feet[0].z = -0.2;
                hit.lean.x = -0.2;
                hit.hips = v(0.0, 0.0, 0.18);
            }
            // Sits back, then throws itself forward with both points together.
            ForwardSmash | Rush => {
                wind.hips = v(0.0, -0.32, -0.22);
                wind.chest.x = 0.3;
                if m == Rush {
                    wind.hips = v(0.0, 0.12, -0.1);
                    wind.lean.x = -0.45;
                    wind.feet = [v(-0.2, 0.42, 0.12), v(0.2, 0.42, 0.12)];
                }
                hit.lean.x = -1.3;
                hit.hips = v(0.0, 0.0, 0.12);
                hit.feet = [v(-0.09, 0.12, 0.0), v(0.09, 0.12, 0.0)];
                hit.toes = [1.45; 2];
            }
            UpTilt | UpSmash | Uair => {
                wind.hips.y = -0.34;
                hit.hips.y = 0.16;
                hit.feet = [v(-0.26, 0.26, -0.05), v(0.26, 0.26, -0.1)];
                hit.toes = [1.0; 2];
                if kind == Kind::Flyer {
                    hit.lean.x = 0.45;
                }
            }
            Rise => {
                wind.hips.y = -0.4;
                hit.hips.y = 0.05;
                hit.feet = [v(-0.24, 0.42, 0.05), v(0.24, 0.42, 0.05)];
                hit.toes = [1.0; 2];
            }
            // Round on one foot, twice. The foot passes the front and the back as each hit lands.
            DownTilt | DownSmash => {
                wind.hips.y = -0.2;
                hit.hips.y = -0.12;
                hit.feet = [v(-0.05, 0.13, 0.0), v(0.05, 0.4, 0.62)];
                spin.y = ((frame - 4.0) / 10.0).clamp(0.0, 2.0) * TAU;
            }
            Bair => {
                hit.lean.x = 0.55;
                hit.feet = [v(-0.08, 0.42, -0.62), v(0.24, 0.35, 0.05)];
                hit.toes = [2.2, 0.8];
            }
            Dair => {
                wind.feet = [v(-0.2, 0.5, 0.1), v(0.2, 0.5, 0.1)];
                hit.feet = [v(-0.08, 0.2, 0.0), v(0.08, 0.2, 0.0)];
                hit.toes = [1.5; 2];
            }
            _ => {
                wind.feet[1] = v(0.24, 0.5, -0.2);
                hit.feet = [v(-0.24, 0.4, -0.1), v(0.02, 0.7, 0.6)];
                hit.toes = [0.8, 0.1];
                hit.lean.x = -0.2;
            }
        }
    } else {
        use Move::*;
        match m {
            Jab1 => {
                hit.hands[0] = v(-0.05, 1.45, 0.86);
                hit.chest = v(0.14, 0.62, 0.0);
            }
            Jab2 => {
                wind.hands[1] = v(0.24, 1.32, 0.10);
                hit.hands[1] = v(0.04, 1.45, 0.92);
                hit.chest = v(0.2, -0.55, 0.0);
                hit.hips.z = 0.06;
            }
            Jab3 | Fair => {
                // Both palms, driven by electricity.
                wind.hands = [v(-0.2, 1.12, 0.10), v(0.2, 1.12, 0.10)];
                wind.chest = v(-0.1, 0.0, 0.0);
                let up = if m == Fair { 1.05 } else { 1.2 };
                hit.hands = [v(-0.09, up + 0.12, 0.98), v(0.09, up + 0.08, 0.98)];
                hit.chest = v(0.34, 0.0, 0.0);
                hit.fist = 0.1;
                hit.hips.z = 0.1;
                if m == Fair {
                    hit.feet = [v(-0.12, 0.3, -0.35), v(0.14, 0.45, -0.2)];
                }
            }
            ForwardTilt => {
                // A crescent: the back leg all but straight, from low outside to head height across him, and he
                // leans back under it.
                wind.hips.y = -0.14;
                wind.feet[1] = v(0.24, 0.40, 0.10);
                wind.toes[1] = 0.4;
                wind.chest = v(0.22, 0.55, 0.0);
                let over = ((frame - first) / (last - first)).clamp(0.0, 1.0);
                let up = -0.55 + 1.15 * over;
                hit.lean = v(-0.08 - 0.34 * over, 0.0, -0.16);
                hit.hips = v(0.0, -0.03, 0.08 - 0.06 * over);
                hit.chest = v(0.2, 0.10 - 0.45 * over, 0.0);
                hit.feet[1] = v(0.26 - 0.36 * over, HIP + 0.93 * up.sine(), 0.93 * up.cosine());
                hit.hands = [v(-0.18, 1.36, 0.38), v(0.36, 1.08, 0.10)];
                hit.toes = [0.0, 0.25];
            }
            UpSmash => {
                wind.hips.y = -0.46;
                wind.hands[1] = v(0.24, 0.62, 0.05);
                wind.chest = v(0.35, 0.5, 0.0);
                let over = ((frame - first) / (last - first)).clamp(0.0, 1.0);
                hit.hands[1] = v(0.08, 2.15, 0.45 - over * 0.55);
                hit.hands[0] = v(-0.22, 1.16, 0.22);
                hit.chest = v(-0.38, -0.5, 0.0);
                hit.head = v(-0.5, 0.0, 0.0);
                hit.hips = v(0.0, 0.05, 0.06);
                hit.feet = [v(-0.12, 0.10, 0.14), v(0.16, 0.10, -0.26)];
                hit.toes = [0.7, 0.9];
            }
            DownTilt => {
                wind.hips.y = -0.42;
                hit.hips = v(0.0, -0.48, -0.05);
                hit.chest = v(0.35, 0.3, 0.0);
                hit.feet[1] = v(0.05, 0.2, 0.95);
                hit.hands = [v(-0.24, 1.00, 0.30), v(0.32, 0.92, 0.24)];
            }
            DownSmash => {
                wind.hips.y = -0.4;
                hit.hips.y = -0.5;
                hit.feet[1] = v(0.05, 0.16, 0.88);
                hit.hands = [v(-0.32, 0.92, 0.22), v(0.36, 0.88, 0.16)];
                // Round on the ball of the other foot, right under him.
                hit.feet[0] = v(0.0, 0.12, -0.12);
                hit.toes[0] = 0.3;
                wind.feet[0] = v(-0.10, 0.08, 0.20);
                spin.y = turn(7.0, 21.0); // front on frame 7, back on frame 14
            }
            ForwardSmash => {
                // The big straight, wound up from the back foot.
                wind.hips = v(0.0, -0.24, -0.26);
                wind.lean.x = -0.14;
                wind.chest = v(0.05, 1.3, 0.0);
                wind.head = v(0.0, -1.0, 0.0);
                wind.hands = [v(-0.06, 1.36, 0.52), v(0.42, 1.24, -0.24)];
                wind.feet = [v(-0.16, 0.14, 0.34), v(0.22, 0.08, -0.42)];
                hit.hips = v(0.0, -0.3, 0.34);
                hit.lean.x = 0.2;
                hit.chest = v(0.3, -1.1, 0.0);
                hit.head = v(-0.3, 0.75, 0.0);
                hit.hands = [v(-0.18, 1.14, 0.32), v(0.0, 1.3, 1.3)];
                hit.fists[1] = 1.4;
                hit.feet = [v(-0.16, 0.08, 0.72), v(0.2, 0.09, -0.50)];
                hit.toes[1] = 0.7;
            }
            Nair => {
                // Out of the hip, the leg all but straight, and the other one drawn up under him.
                wind.feet = [v(-0.08, 0.60, 0.30), v(0.14, 0.44, -0.10)];
                wind.toes = [0.6, 0.9];
                hit.feet = [v(-0.05, 0.64, 0.80), v(0.14, 0.50, -0.06)];
                hit.toes = [0.2, 0.9];
                hit.chest = v(0.22, 0.20, 0.0);
                hit.lean.x = -0.25;
                hit.hands = [v(-0.26, 1.38, 0.34), v(0.38, 1.14, 0.12)];
                hit.fist = 0.9;
            }
            Bair => {
                wind.feet = [v(-0.12, 0.6, 0.3), v(0.12, 0.6, 0.3)];
                hit.feet = [v(-0.09, 0.95, -0.85), v(0.12, 0.6, 0.0)];
                hit.lean.x = 0.75;
                hit.hands = [v(-0.30, 1.26, 0.30), v(0.34, 1.18, 0.26)];
                hit.fist = 0.9;
                hit.chest = v(0.1, 0.5, 0.0);
                hit.head = v(-0.2, 0.8, 0.0);
                // The target is given before the lean, so straighten it out again.
                hit.feet[0] = v(-0.09, 0.32, -0.7);
            }
            Uair => {
                // Flip, feet over head.
                spin.x = -turn(0.0, 15.0);
                wind.feet = [v(-0.12, 0.55, 0.3), v(0.12, 0.55, 0.3)];
                hit.feet = [v(-0.08, 0.0, 0.12), v(0.1, 0.25, 0.2)];
                hit.hands = [v(-0.36, 1.16, 0.22), v(0.36, 1.16, 0.22)];
                hit.fist = 0.9;
            }
            Dair => {
                wind.feet = [v(-0.1, 0.62, 0.25), v(0.1, 0.62, 0.25)];
                wind.hands = [v(-0.40, 1.56, 0.18), v(0.40, 1.56, 0.18)];
                hit.feet = [v(-0.05, 0.02, 0.1), v(0.07, 0.05, 0.05)];
                hit.hands = [v(-0.44, 1.52, 0.14), v(0.44, 1.52, 0.14)];
                hit.fist = 0.9;
                hit.toes = [0.9, 0.9];
            }
            Bolt => {
                wind.hands[1] = v(0.32, 1.18, 0.04);
                wind.chest.y = 0.8;
                hit.hands[1] = v(0.05, 1.42, 0.9);
                hit.chest = v(0.08, -0.45, 0.0);
                hit.fist = 0.0;
            }
            Rush => {
                wind.hips = v(0.0, -0.32, -0.1);
                wind.lean.x = 0.2;
                hit.lean.x = 1.15;
                hit.hands = [v(-0.24, 0.85, -0.2), v(0.06, 2.0, 0.1)];
                hit.feet = [v(-0.09, 0.1, -0.12), v(0.1, 0.3, 0.0)];
                hit.toes = [1.1, 1.1];
                hit.head.x = -0.7;
                hit.body = v(0.93, 0.93, 1.12);
            }
            Rise => {
                wind.hips.y = -0.42;
                wind.hands = [v(-0.3, 0.7, -0.1), v(0.3, 0.7, -0.1)];
                hit.hands = [v(-0.24, 0.85, -0.05), v(0.08, 2.2, 0.08)];
                hit.feet = [v(-0.09, 0.08, -0.06), v(0.1, 0.32, 0.12)];
                hit.toes = [1.0, 0.9];
                hit.body = v(0.93, 1.14, 0.93);
                hit.head.x = -0.5;
                // Tip along the way it goes.
                let (along, side) = (flat(f.vel).dot(f.facing), flat(f.vel).dot(f.right()));
                hit.lean = v((along * 1.6).clamp(-0.7, 0.7), 0.0, (side * 1.6).clamp(-0.7, 0.7));
                spin.y = turn(5.0, 20.0) * 2.0;
                if frame >= 17.0 {
                    // Thrown open as it bursts.
                    hit.hands = [v(-0.72, 1.62, 0.1), v(0.72, 1.62, 0.1)];
                    hit.feet = [v(-0.26, 0.2, -0.1), v(0.26, 0.26, 0.05)];
                    hit.body = v(1.06, 0.98, 1.06);
                    hit.fist = 0.0;
                }
            }
            SkySpin => {
                wind.hands = [v(-0.12, 1.3, 0.3), v(0.12, 1.2, 0.3)];
                wind.chest.y = 0.6;
                hit.hands = [v(-0.86, 1.42, 0.0), v(0.86, 1.42, 0.0)];
                hit.feet = [v(-0.09, 0.10, -0.05), v(0.10, 0.34, 0.16)];
                hit.toes = [1.1, 0.8];
                hit.chest = Vec3::ZERO;
                hit.fist = 0.1;
                spin.y = turn(2.0, 22.0) * 3.0;
            }
            SkyLance => {
                wind.hands = [v(-0.2, 1.35, 0.4), v(0.4, 1.2, -0.4)];
                wind.chest = v(0.1, 0.9, 0.0);
                wind.feet = [v(-0.12, 0.5, 0.2), v(0.14, 0.4, -0.2)];
                hit.lean.x = 1.25;
                hit.chest = v(0.0, -0.35, 0.0);
                hit.hands = [v(-0.26, 0.86, -0.18), v(0.05, 2.08, 0.08)];
                hit.feet = [v(-0.08, 0.08, -0.12), v(0.10, 0.34, 0.12)];
                hit.toes = [1.2, 1.0];
                hit.head.x = -0.8;
                hit.fists[1] = 1.2;
                hit.body = v(0.94, 0.94, 1.1);
            }
            SkyArc => {
                // Over backwards, heels drawing the arc.
                spin.x = -turn(1.0, 18.0);
                wind.feet = [v(-0.1, 0.5, 0.25), v(0.1, 0.5, 0.25)];
                hit.feet = [v(-0.07, 0.0, 0.3), v(0.09, 0.08, 0.42)];
                hit.hands = [v(-0.62, 1.4, -0.1), v(0.62, 1.4, -0.1)];
                hit.chest.x = -0.25;
                hit.toes = [0.9, 0.9];
            }
            SkyDrop => {
                wind.feet = [v(-0.1, 0.66, 0.2), v(0.1, 0.7, 0.2)];
                wind.hands = [v(-0.3, 1.8, 0.1), v(0.3, 1.8, 0.1)];
                wind.hips.y = 0.12;
                hit.lean.x = -0.22;
                hit.feet = [v(-0.08, 0.52, 0.1), v(0.05, -0.02, 0.06)];
                hit.hands = [v(-0.5, 1.7, -0.2), v(0.46, 1.75, -0.24)];
                hit.toes = [0.6, 0.9];
                hit.head.x = 0.4;
                hit.body = v(0.95, 1.08, 0.95);
            }
            DashAttack | UpTilt => {} // have their own
            Discharge => {
                wind.hips.y = -0.3;
                wind.chest.x = 0.6;
                wind.hands = [v(-0.12, 1.1, 0.25), v(0.12, 1.1, 0.25)];
                hit.hips.y = 0.0;
                hit.chest.x = -0.35;
                hit.head.x = -0.35;
                hit.hands = [v(-0.72, 1.25, -0.05), v(0.72, 1.25, -0.05)];
                hit.fist = 0.0;
            }
        }
    }
    let (first, last) = if m == Move::Discharge { (14.0, 26.0) } else { (first, last) };
    let third = kind == Kind::Third;
    if third {
        gather(&base, &mut wind, &mut hit);
    }
    let end = d.iasa as f32;
    // Load, let go from the hips, snap through and past the mark, ride it out, then gather back in.
    let hang = last + ((end - last) * 0.32).clamp(2.0, 9.0);
    let strike = first - 2.0;
    // The body is on its way before the hand or foot is.
    let ahead = (first * 0.3).clamp(1.0, 4.0);
    let (pose, rate) = if frame < strike {
        // Still going deeper when it lets go: a pose that has arrived is a pose that is held.
        let deep = if f.charge > 0 {
            1.1
        } else {
            0.7 + 0.45 * smooth(frame, (strike - 1.0).max(1.0))
        };
        let mut p = base.lerp(&wind, deep);
        if f.charge > 0 {
            let s = (t * 60.0 * 2.1).sine() * 0.012 * (1.0 + f.charge as f32 / 40.0);
            p.hips.x += s;
            p.chest.z += s * 2.0;
        } else if third && frame >= strike - ahead {
            p.hips = p.hips.lerp(hit.hips, 0.6);
            p.pelvis = p.pelvis.lerp(hit.pelvis, 0.8);
            p.chest = p.chest.lerp(hit.chest, 0.25);
            p.head = p.head.lerp(hit.head, 0.7);
        }
        (p, if first > 9.0 { 0.36 } else { 0.58 })
    } else if frame < first + 2.0 {
        (base.lerp(&hit, 1.1), 0.8)
    } else {
        // While it can still hit it only drifts, or the blow would leave the place it is drawn at.
        let live = (last - first - 2.0).max(1.0);
        let on = ((frame - first - 2.0) / live).clamp(0.0, 1.0) * 0.10;
        let k = on + ((frame - last) / (hang - last)).clamp(0.0, 1.0) * (1.0 - on);
        let out = match spent(kind, m, &hit) {
            Some(past) => hit.lerp(&past, 1.0 - (1.0 - k) * (1.0 - k)),
            _ => through(&base, &wind, &hit, k, third),
        };
        if m == Move::ForwardTilt && third && frame <= last {
            // The foot keeps up with its arc, or it would cut the corner with a bent knee.
            (hit, 0.85)
        } else if frame <= hang {
            (out, 0.5)
        } else {
            // The weight comes down under him first, then the hands come up again.
            let k = (frame - hang) / (end - hang).max(6.0);
            let low = settling(&base, &hit, f.grounded && third);
            if k < 0.45 {
                (out.lerp(&low, smooth(k, 0.45)), 0.42)
            } else {
                (low.lerp(&base, smooth(k - 0.45, 0.55)), 0.36)
            }
        }
    };
    let mut pose = pose;
    if third && f.grounded {
        stand(&mut pose);
    }
    Goal { pose, rate, spin }
}

/// `phase` is how far along its steps it is, or how far the ball has turned.
pub fn goal(f: &Fighter, manner: Manner, phase: f32, t: f32) -> Goal {
    let third = figure(f, manner, phase, t);
    if f.kind == Kind::Ball {
        ball::goal(f, third, manner, phase)
    } else {
        third
    }
}

/// Whose body it moves like.
fn like(kind: Kind) -> Kind {
    if kind == Kind::Ball { Kind::Third } else { kind }
}

fn figure(f: &Fighter, manner: Manner, phase: f32, t: f32) -> Goal {
    let kind = like(f.kind);
    let rest = match manner {
        Manner::Ready => stance(kind, t),
        Manner::Calm => relaxed(t),
        Manner::Talk => talking(t),
        Manner::Steer { startled } => steering(f, startled, t),
    };
    let air = airborne(kind, f.vel.y);
    let robot = kind != Kind::Third;
    let frame = f.frame as f32;
    let mut spin = Vec3::ZERO;
    let (pose, rate) = match f.action {
        Action::Attack { m, .. } => {
            if let Some((_, d)) = f.move_data() {
                return attack(f, m, &d, t);
            }
            (rest, 0.2)
        }
        Action::Idle | Action::Out => (rest, if manner == Manner::Ready { 0.18 } else { 0.1 }),
        Action::Crouch => {
            let mut p = rest;
            p.hips.y -= if robot { 0.26 } else { 0.42 };
            p.chest = v(0.5, 0.2, 0.0);
            p.head.x = -0.35;
            if !robot {
                p.hands = [v(-0.24, 0.95, 0.42), v(0.3, 0.8, 0.2)];
                p.feet = [v(-0.2, 0.08, 0.24), v(0.24, 0.1, -0.24)];
            }
            (p, 0.42)
        }
        Action::RunTurn { to } if flat(f.vel).dot(to) <= 0.0 => {
            // Low and leaning back against the slide, one foot out in front, already looking back.
            let mut p = rest;
            p.hips = v(0.0, if robot { -0.1 } else { -0.24 }, -0.02);
            p.lean.x = -0.34;
            if !robot {
                p.chest = v(0.42, -0.6, 0.0);
                p.head = v(0.0, -0.5, 0.0);
                p.feet = [v(-0.15, 0.09, 0.02), v(0.13, 0.10, 0.54)];
                p.toes = [0.05, -0.2];
                p.hands = [v(-0.36, 1.02, 0.04), v(0.38, 1.16, 0.34)];
                keep_feet(&mut p, HIP);
            }
            (p, 0.45)
        }
        Action::Walk | Action::Dash | Action::Run | Action::RunTurn { .. } if !robot => {
            // From how fast it really goes: a full push of the stick is already a run.
            let burst = if f.action == Action::Dash {
                // Low for as long as it can still turn back, so that a dash dance never stands up.
                ((14.0 - frame) / 6.0).clamp(0.0, 1.0)
            } else if matches!(f.action, Action::RunTurn { .. }) {
                0.45
            } else {
                0.0
            };
            let own = if f.kind == Kind::Ball { ball::STEP } else { 1.0 };
            (travel(flat(f.vel).length() * 60.0 / own, phase, burst), 1.0)
        }
        Action::Walk | Action::Dash | Action::Run | Action::RunTurn { .. } => (stride(kind, flat(f.vel).length() * 60.0, phase), 1.0),
        Action::Skid if !robot => {
            // Heels in, weight back, arms thrown out to stop.
            let mut p = rest;
            p.lean.x = -0.30;
            p.hips = v(0.0, -0.20, -0.02);
            p.chest = v(0.34, -0.25, 0.0);
            p.head = v(0.0, 0.1, 0.0);
            p.feet = [v(-0.12, 0.10, 0.52), v(0.15, 0.09, 0.06)];
            p.toes = [-0.22, 0.08];
            p.hands = [v(-0.40, 1.14, 0.30), v(0.42, 1.12, 0.14)];
            p.fist = 0.4;
            keep_feet(&mut p, HIP);
            (p, 0.4)
        }
        Action::Skid => {
            let mut p = rest;
            p.lean.x = -0.25;
            p.feet[0].z = 0.42;
            p.hips.y -= 0.08;
            (p, 0.35)
        }
        Action::JumpSquat { .. } if !robot => {
            // Down with the arms swung back, then up through the legs onto the toes, arms ahead of it.
            let up = smooth(frame - 1.5, f.stats().jump_squat as f32);
            let mut p = rest;
            p.hips = v(0.0, -0.40 + 0.40 * up, -0.05 * (1.0 - up));
            p.lean.x = 0.16 * (1.0 - up);
            p.chest = v(0.52 - 0.48 * up, 0.12, 0.0);
            p.head = v(-0.38 + 0.16 * up, -0.08, 0.0);
            let (back, front) = (
                [v(-0.36, 0.80, -0.06), v(0.38, 0.78, -0.08)],
                [v(-0.30, 1.28, 0.42), v(0.32, 1.24, 0.38)],
            );
            p.hands = [back[0].lerp(front[0], up), back[1].lerp(front[1], up)];
            p.feet = [v(-0.14, 0.09 + 0.08 * up, 0.12), v(0.16, 0.09 + 0.08 * up, -0.14)];
            keep_feet(&mut p, HIP);
            p.toes = p.toes.map(|t| t + 0.6 * up);
            p.elbows = 0.6 * (1.0 - up);
            (p, 0.72)
        }
        Action::JumpSquat { .. } | Action::Land { .. } => {
            let mut p = rest;
            p.hips.y -= if robot { 0.14 } else { 0.28 };
            p.chest.x += 0.3;
            if !robot {
                // Arms still coming down after the body.
                p.hands = [v(-0.38, 1.10, 0.28), v(0.40, 1.02, 0.22)];
            }
            (p, 0.55)
        }
        Action::Air | Action::Helpless => {
            let (p, rate, turn) = jumping(f, frame);
            spin = turn;
            (p, rate)
        }
        Action::Fly if kind == Kind::Flyer => {
            // Tips the way it is going, legs trailing.
            let (along, side) = (flat(f.vel).dot(f.facing) / 0.17, flat(f.vel).dot(f.right()) / 0.17);
            let mut p = air;
            p.lean = v(along.clamp(-0.6, 1.0) * 0.42, 0.0, side * 0.35);
            for (i, foot) in p.feet.iter_mut().enumerate() {
                foot.z += (t * 3.1 + i as f32 * 1.4).sine() * 0.05 - along * 0.1;
            }
            p.hips.y = (t * 4.0).sine() * 0.03;
            (p, 0.14)
        }
        Action::Fly => {
            // Upright when hovering, laid out flat at speed.
            let along = flat(f.vel).dot(f.facing) / 0.234;
            let side = flat(f.vel).dot(f.right()) / 0.234;
            let mut p = air;
            let fast = along.clamp(-0.4, 1.0);
            p.lean = v(fast * 1.2, 0.0, side * 0.5);
            p.head = v(-fast * 0.85, 0.0, 0.0);
            p.chest = v(0.0, 0.0, 0.0);
            let sway = (t * 5.0).sine() * 0.02;
            let k = fast.max(0.0);
            p.hands = [
                v(-0.46 + k * 0.14, 1.0 - k * 0.1 + sway, 0.12 - k * 0.3),
                v(0.46 - k * 0.14, 1.0 - k * 0.1 - sway, 0.12 - k * 0.3),
            ];
            p.feet = [v(-0.1, 0.12 + sway, -0.1), v(0.12, 0.3 - k * 0.14 - sway, 0.04 - k * 0.1)];
            p.toes = [1.0, 0.9];
            p.fist = 0.35;
            (p, 0.16)
        }
        Action::AirDodge { .. } | Action::SpotDodge => {
            let mut p = if f.grounded { rest } else { air };
            p.lean = v(-0.25, 0.7, 0.35);
            p.hands = [v(-0.2, 1.3, 0.2), v(0.2, 1.2, 0.15)];
            (p, 0.4)
        }
        // On the spot: down on one hand, and up from it.
        Action::Tech { dir } if dir.length() == 0.0 => {
            let k = 1.0 - (frame / 20.0).min(1.0);
            let low = k * k * (3.0 - 2.0 * k);
            let mut p = rest;
            p.hips.y -= 0.42 * low;
            p.chest.x += 0.75 * low;
            p.head.x -= 0.55 * low;
            if !robot {
                p.feet = [v(-0.2, 0.09, 0.12), v(0.24, 0.10, -0.38 * low)];
                p.hands = [p.hands[0].lerp(v(-0.26, 0.12, 0.5), low), p.hands[1].lerp(v(0.38, 0.95, 0.10), low)];
                keep_feet(&mut p, HIP);
            }
            (p, 0.5)
        }
        Action::Roll { dir } | Action::Tech { dir } if robot => {
            // Down on folded legs, once round like a top, and up again.
            let k = ((frame - 3.0) / 13.0).clamp(0.0, 1.0);
            let down = smooth(frame, 4.0) * (1.0 - smooth(frame - 17.0, 9.0));
            let mut p = rest;
            p.hips.y -= 0.34 * down;
            p.lean = v(dir.dot(f.facing) * 0.35, 0.0, dir.dot(f.right()) * 0.35) * down * (1.0 - k);
            spin.y = smooth(k, 1.0) * TAU;
            (p, 0.7)
        }
        Action::Roll { dir } | Action::Tech { dir } => {
            // Whoever lands into it has the crouch behind them already.
            let start = if matches!(f.action, Action::Roll { .. }) { 4.0 } else { 3.0 };
            let (p, turn) = rolling(&rest, frame, start, v(dir.dot(f.facing), 0.0, dir.dot(f.right())));
            spin = turn;
            // Once it turns, everything has to stay where the floor is.
            (
                p,
                if frame < start {
                    0.5
                } else if frame < start + TURN {
                    1.0
                } else {
                    0.75
                },
            )
        }
        Action::Shield | Action::ShieldStun { .. } => {
            let mut p = rest;
            p.hips.y -= 0.1;
            p.chest = v(0.28, 0.0, 0.0);
            p.hands = if robot {
                [v(-0.25, 1.3, 0.5), v(0.25, 1.3, 0.5)]
            } else {
                [v(-0.11, 1.5, 0.3), v(0.11, 1.42, 0.32)]
            };
            p.head.x = 0.15;
            if matches!(f.action, Action::ShieldStun { .. }) {
                p.hips.z = -0.12;
            }
            (p, 0.5)
        }
        // The arms open again.
        Action::Lower => (rest, 0.28),
        // One arm thrown out, straight into the blow.
        Action::Parry => {
            let mut p = rest;
            p.hips = v(0.0, -0.16, 0.1);
            p.chest = v(0.12, 0.65, 0.0);
            p.hands = [v(-0.12, 1.5, if robot { 0.8 } else { 0.72 }), v(0.34, 1.12, 0.10)];
            p.feet = [v(-0.16, 0.08, 0.34), v(0.18, 0.08, -0.3)];
            p.head = v(-0.05, -0.4, 0.0);
            p.fist = 0.15;
            (p, 0.8)
        }
        Action::Dizzy => {
            let mut p = rest;
            p.lean = v((t * 3.0).sine() * 0.12, 0.0, (t * 2.3).cosine() * 0.16);
            p.hands = [v(-0.32, 0.85, 0.08), v(0.34, 0.85, 0.05)];
            p.head = v(0.45, 0.0, (t * 2.3).sine() * 0.3);
            (p, 0.15)
        }
        Action::Grab => {
            let mut p = if f.grounded { rest } else { air };
            let out = (5.0..16.0).contains(&frame);
            let reach = if out { 0.95 } else { 0.3 };
            p.hands = [v(-0.2, 1.2, reach), v(0.2, 1.2, reach)];
            p.chest = v(if out { 0.35 } else { 0.0 }, 0.0, 0.0);
            p.hips.z = if out { 0.12 } else { 0.0 };
            p.fist = 0.2;
            (p, 0.45)
        }
        Action::Holding { .. } => {
            let mut p = if f.grounded { rest } else { air };
            p.hands = [v(-0.18, 1.3, 0.68), v(0.18, 1.3, 0.68)];
            p.chest = v(0.1, 0.0, 0.0);
            (p, 0.4)
        }
        Action::Throwing { t: throw } => {
            let mut p = if f.grounded { rest } else { air };
            let go = frame >= THROW_RELEASE as f32 - 3.0;
            p.chest = v(-0.15, 0.7, 0.0);
            p.hands = [v(-0.1, 1.2, 0.5), v(0.3, 1.2, 0.35)];
            if go {
                p.chest = v(0.35, -0.5, 0.0);
                let to = match throw {
                    Throw::Up | Throw::AirUp => v(0.0, 2.1, 0.15),
                    Throw::AirDown => v(0.0, 0.2, 0.6),
                    Throw::Down => v(0.0, 0.5, 0.6),
                    _ => v(0.0, 1.3, 0.95),
                };
                p.hands = [to - v(0.16, 0.0, 0.0), to + v(0.16, 0.0, 0.0)];
            }
            if throw == Throw::Back {
                spin.y = (frame / THROW_RELEASE as f32).min(1.0) * PI;
                if frame > THROW_RELEASE as f32 + 6.0 {
                    spin.y = PI + ((frame - THROW_RELEASE as f32 - 6.0) / 11.0).min(1.0) * PI;
                }
            }
            (p, 0.5)
        }
        Action::Held => {
            let mut p = air;
            p.chest.x = -0.2;
            p.head.x = -0.2;
            (p, 0.4)
        }
        Action::Hurt { frames, tumble } => {
            // Thrown the way it was hit: chest first from behind, folded from below.
            let push = flat(f.knock).dot(f.facing);
            let from_behind = push > 0.02;
            let k = if from_behind { -1.0 } else { 1.0 };
            let rising = (f.knock.y / f.knock.length().max(0.001)).clamp(0.0, 1.0);
            let mut p = air;
            p.chest = v(-0.5 * k + rising * 0.5, 0.35, 0.12);
            p.head = v(if from_behind { -0.55 } else { 0.35 }, -0.2, 0.15);
            p.hands = if robot {
                [v(-0.8, 1.35, 0.3), v(0.8, 1.2, 0.3)]
            } else if from_behind {
                [v(-0.44, 1.30, -0.02), v(0.46, 1.12, 0.06)]
            } else {
                // The guard is knocked open: one arm still half up, the other down at his side.
                [v(-0.34, 1.38, 0.32), v(0.44, 1.04, 0.14)]
            };
            p.feet = [v(-0.18, 0.28, 0.48 * k), v(0.2, 0.42, 0.22 * k)];
            p.toes = [0.5, 0.7];
            p.fist = 0.45;
            if tumble && !f.grounded {
                // Laid out along the launch while stunned, then turning over and over.
                p.lean.x = -k * (1.0 - rising * 0.5);
                spin.x = -(frame - frames as f32).max(0.0) * 0.16 * k;
            } else {
                p.lean = v(-0.34 * k, 0.0, 0.1);
                p.hips.z = -0.14 * k;
                if f.grounded {
                    p.feet = [v(-0.2, 0.08, 0.16), v(0.22, 0.1, -0.34 * k)];
                    p.hips.y = -0.12;
                }
            }
            (p, if frame > frames as f32 { 0.2 } else { 0.5 })
        }
        Action::Down | Action::Blackout { .. } if f.grounded => {
            let mut p = rest;
            let front = matches!(f.action, Action::Blackout { .. });
            p.lean.x = if front { 1.5 } else { -1.5 };
            p.hips.y = if robot { -0.45 } else { -0.84 };
            p.chest = Vec3::ZERO;
            p.head = v(0.0, 0.5, 0.0);
            p.hands = [v(-0.55, 1.35, 0.0), v(0.5, 0.95, 0.0)];
            p.feet = [v(-0.2, 0.1, 0.0), v(0.2, 0.14, 0.03)];
            p.toes = [0.9, 0.9];
            p.fist = 0.3;
            (p, 0.24)
        }
        Action::Down | Action::Blackout { .. } => {
            let mut p = air;
            p.lean.x = 0.9;
            p.head.x = 0.5;
            p.hands = [v(-0.4, 1.0, 0.45), v(0.4, 0.95, 0.4)];
            p.feet = [v(-0.14, 0.25, 0.2), v(0.16, 0.3, 0.12)];
            p.fist = 0.2;
            (p, 0.1)
        }
        Action::GetUp { .. } => {
            let mut p = rest;
            p.hips.y -= (1.0 - frame / 26.0).max(0.0) * 0.4;
            p.chest.x = (1.0 - frame / 26.0).max(0.0) * 0.7;
            (p, 0.2)
        }
        Action::Ledge => {
            let mut p = air;
            // The edge is 1.75 above where he is, and just ahead. He hangs from straight arms.
            p.hips.y -= 0.3;
            p.hands = [v(-0.24, 1.8, 0.33), v(0.24, 1.8, 0.33)];
            p.feet = [v(-0.1, -0.2, 0.0), v(0.12, -0.05, 0.1)];
            p.chest = Vec3::ZERO;
            p.head.x = -0.35;
            p.fist = 0.6;
            (p, 0.4)
        }
        Action::Climb { .. } => {
            let mut p = rest;
            p.hips.y = -0.35;
            p.chest.x = 0.6;
            p.hands = [v(-0.3, 0.75, 0.4), v(0.3, 0.75, 0.4)];
            p.feet[0] = v(-0.15, 0.4, 0.3);
            (p, 0.3)
        }
        Action::Respawn => (air, 0.2),
    };
    Goal { pose, rate, spin }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the sole touches the ground, given what `rig.rs` will do with the pose.
    fn sole(p: &Pose, i: usize) -> (f32, f32) {
        let (s, c) = p.lean.x.both();
        let (y, z) = (p.feet[i].y - HIP, p.feet[i].z);
        let (y, z) = (HIP + y * c - z * s, y * s + z * c);
        let (s, c) = (p.toes[i] + p.lean.x).both();
        let at = |ahead: f32| (y - SOLE * c - ahead * s, z - SOLE * s + ahead * c);
        let (toe, heel) = (at(BALL), at(-HEEL));
        if toe.0 < heel.0 {
            (toe.0, toe.1 - BALL)
        } else {
            (heel.0, heel.1 + HEEL)
        }
    }

    #[test]
    fn feet_on_the_ground_do_not_slide() {
        for speed in [0.6, 1.5, 3.0, 5.6, 6.84, 13.3] {
            let g = gait(speed);
            let start = sole(&travel(speed, 0.0, 0.0), 0).1;
            for n in 0..40 {
                let u = g.ground * n as f32 / 40.0;
                let (up, ahead) = sole(&travel(speed, u * TAU, 0.0), 0);
                assert!(up.abs() < 0.002, "{speed} m/s: {up} off the ground");
                assert!(
                    (ahead + u * g.long - start).abs() < 0.004,
                    "{speed} m/s: slid {}",
                    ahead + u * g.long - start
                );
            }
        }
    }

    #[test]
    fn robots_stay_where_they_step() {
        for speed in [0.6, 2.0, 5.0, 9.7] {
            let (long, ground) = tread(speed);
            let at = |u: f32| {
                let p = stride(Kind::Robot, speed, u * TAU);
                let (s, c) = p.lean.x.both();
                let (y, z) = (p.feet[0].y - SHELL, p.feet[0].z);
                let (y, z) = (SHELL + y * c - z * s, y * s + z * c);
                let (s, c) = (p.toes[0] + p.lean.x).both();
                (y - 0.13 * c + SPIKE * -s, z - 0.13 * s + SPIKE * c)
            };
            let start = at(0.0).1;
            for n in 0..40 {
                let u = ground * n as f32 / 40.0;
                let (up, ahead) = at(u);
                assert!(up.abs() < 0.002, "{speed} m/s: {up} off the ground");
                assert!((ahead + u * long - start).abs() < 0.004, "{speed} m/s: slid");
            }
            for n in 0..400 {
                let a = n as f32 / 400.0 * TAU;
                let (p, q) = (stride(Kind::Robot, speed, a), stride(Kind::Robot, speed, a + 0.005));
                assert!(p.feet[0].distance(q.feet[0]) < 0.005 * long.max(1.5), "{speed} m/s: jump at {a}");
            }
        }
    }

    #[test]
    fn strides_have_no_jumps_and_stay_above_ground() {
        for speed in [0.6, 1.5, 3.0, 5.6, 6.84, 13.3] {
            let g = gait(speed);
            let step = pace(Kind::Third, speed) * speed / 60.0;
            let ticks = TAU / step;
            assert!((16.0..90.0).contains(&ticks), "{speed} m/s: {ticks} ticks a stride");
            for n in 0..400 {
                let a = n as f32 / 400.0 * TAU;
                let (p, q) = (travel(speed, a, 0.0), travel(speed, a + 0.005, 0.0));
                for i in 0..2 {
                    assert!(sole(&p, i).0 > -0.012, "{speed} m/s: foot under the ground at {a}");
                    assert!(p.feet[i].distance(q.feet[i]) < 0.005 * g.long.max(1.5), "{speed} m/s: jump at {a}");
                }
            }
        }
    }
}
