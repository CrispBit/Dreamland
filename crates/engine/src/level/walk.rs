//! A body that can run, jump twice, jump off walls and hang from edges, and fly if it has [`Wings`]. It moves in
//! three dimensions: this has nothing to do with how a fight feels.

use super::{Level, STEP, Shape};
use bevy::math::{Vec2, Vec3, Vec3Swizzles};

const DT: f32 = 1.0 / 60.0;
// As high as the walls were built for, but with some weight on the way down.
const GRAVITY: f32 = 40.0;
const JUMP: f32 = 12.2;
const SECOND: f32 = 11.6;
const WALL: Vec2 = Vec2::new(7.4, 11.6);
const RUN: f32 = 6.4;
const HALF: f32 = 0.3;
pub const TALL: f32 = 1.8;
/// Crates are for climbing. Only walls taller than this are for kicking off.
const KICK: f32 = 2.5;
/// How far below an edge the feet hang.
const HANG: f32 = 1.75;
/// Where an edge has to be above the feet to get hold of it.
const REACH: std::ops::Range<f32> = 1.25..2.1;
/// Ticks of hanging before you can do anything, and of climbing up.
const HOLD: u32 = 8;
const CLIMB: u32 = 24;

/// How fast flying goes along and up, and how quickly it gets there.
const FLY: Vec2 = Vec2::new(11.0, 7.0);
const THRUST: f32 = 30.0;

/// Flying, for whoever can. Two jumps come first: a third press takes off, and so does holding on past the top
/// of one. It lasts until the feet touch the ground.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Wings {
    pub can: bool,
    pub on: bool,
    /// Asked to come down. Holding jump goes up, neither hovers.
    pub sink: bool,
    /// As high as it goes.
    pub top: f32,
    /// Seen from above, the corners of where it goes. None at all is wherever there is a level.
    pub within: &'static [(Vec2, Vec2)],
}

impl Wings {
    pub fn up_to(top: f32) -> Self {
        Self {
            can: true,
            top,
            ..Self::default()
        }
    }
}

/// Hanging from an edge.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    /// Toward the wall.
    pub way: Vec2,
    /// Where the feet are while hanging, and once up.
    pub from: Vec3,
    pub to: Vec3,
    /// How long it has been, and how long of that climbing.
    pub age: u32,
    pub climb: Option<u32>,
}

#[derive(Clone)]
pub struct Walker {
    pub pos: Vec3,
    pub vel: Vec3,
    pub facing: Vec2,
    pub grounded: bool,
    jumps: u8,
    second: bool,
    /// Which way the wall being touched pushes, and how long ago.
    wall: Vec3,
    wall_age: u32,
    pub air: u32,
    steer_lock: u32,
    /// The way the last kick off a wall went, until something else is touched.
    kicked: Vec3,
    pub grip: Option<Grip>,
    /// Until the hands are free to grab again.
    let_go: u32,
    pub wings: Wings,
}

impl Walker {
    pub fn new(pos: Vec3, facing: Vec2) -> Self {
        Self {
            pos,
            vel: Vec3::ZERO,
            facing,
            grounded: true,
            jumps: 1,
            second: false,
            wall: Vec3::ZERO,
            wall_age: 99,
            air: 0,
            steer_lock: 0,
            kicked: Vec3::ZERO,
            grip: None,
            let_go: 0,
            wings: Wings::default(),
        }
    }

    pub fn on_wall(&self) -> bool {
        !self.grounded && self.wall_age < 6 && self.grip.is_none()
    }

    /// The edge in reach on the side `stick` points to, if it can be hung from and stood on.
    fn edge(&self, l: &Level, stick: Vec2) -> Option<Grip> {
        let at = self.pos.xz();
        l.solid().filter(|s| s.ledge).find_map(|s| {
            // The closest point of its outline, and the height of its top a little way in from there.
            let (near, square) = match &s.shape {
                Shape::Box(lo, hi) => (at.clamp(lo.xz(), hi.xz()), true),
                Shape::Hull(h) => (h.nearest(at).0, false),
            };
            let d = near - at;
            let way = match square {
                true if d.x.abs() > d.y.abs() => Vec2::new(d.x.signum(), 0.0),
                true => Vec2::new(0.0, d.y.signum()),
                false => d.normalize_or_zero(),
            };
            let gap = d.dot(way);
            if !(0.0..HALF + 0.08).contains(&gap) || d == Vec2::ZERO || stick.dot(way) < 0.3 {
                return None;
            }
            let top = |p: Vec2| match &s.shape {
                Shape::Box(lo, hi) => (p.cmpge(lo.xz()).all() && p.cmple(hi.xz()).all()).then_some(hi.y),
                Shape::Hull(h) => h.span(p).filter(|s| s.2).map(|s| s.1),
            };
            let brink = at + way * gap;
            let edge = top(brink + way * 0.05)?;
            if !REACH.contains(&(edge - self.pos.y)) {
                return None;
            }
            let hang = brink - way * (HALF + 2e-3);
            let from = Vec3::new(hang.x, edge - HANG, hang.y);
            // Low enough to stand beside is low enough to jump on.
            if self.overlap(l, from).is_some() || l.floor(from).is_some_and(|y| y > from.y - 0.3) {
                return None;
            }
            [0.4, 0.1].iter().find_map(|deep| {
                let p = brink + way * *deep;
                let y = top(p).filter(|y| (y - edge).abs() < STEP)?;
                let to = Vec3::new(p.x, y.max(l.floor(Vec3::new(p.x, y, p.y)).unwrap_or(y)) + 1e-3, p.y);
                let room = Self::new(to, way).free(l);
                room.then_some(Grip {
                    way,
                    from,
                    to,
                    age: 0,
                    climb: None,
                })
            })
        })
    }

    /// One tick on an edge. Returns true when a jump starts.
    fn hang(&mut self, l: &Level, mut g: Grip, stick: Vec2, jump: bool) -> bool {
        g.age += 1;
        self.vel = Vec3::ZERO;
        self.facing = g.way;
        if let Some(t) = g.climb.map(|t| t + 1) {
            g.climb = Some(t);
            let k = t as f32 / CLIMB as f32;
            // Up first, then in over the edge.
            let (up, over) = ((k * 1.6).min(1.0), ((k - 0.35) / 0.65).max(0.0));
            self.pos = g.from + (g.to - g.from) * Vec3::new(over, up, over);
            self.grip = Some(g);
            if t >= CLIMB {
                self.pos = g.to;
                self.grounded = true;
                self.jumps = 1;
                self.air = 0;
                self.grip = None;
            }
            return false;
        }
        // The hands are there at once, the body swings in after them.
        self.pos += (g.from - self.pos) * 0.35;
        self.grip = Some(g);
        let toward = stick.dot(g.way);
        // The edge may be a door that has opened, or somebody lets go.
        let gone = g.age.is_multiple_of(8) && Self { pos: g.from, ..*self }.edge(l, g.way).is_none();
        if gone || g.age > HOLD && toward < -0.5 {
            self.grip = None;
            self.let_go = 24;
        } else if g.age > HOLD && jump && toward < 0.3 {
            // Straight up, or away along the wall.
            self.grip = None;
            self.let_go = 12;
            self.vel = Vec3::Y * JUMP;
            self.jumps = 1;
            self.air = 6;
            return true;
        } else if g.age > HOLD && (toward > 0.5 || jump) {
            self.pos = g.from;
            self.grip = Some(Grip { climb: Some(0), ..g });
        }
        false
    }

    fn overlap(&self, l: &Level, p: Vec3) -> Option<(Vec3, Vec3, bool)> {
        let (lo, hi) = (p - Vec3::new(HALF, 0.0, HALF), p + Vec3::new(HALF, TALL, HALF));
        l.boxes().find(|(a, b, _)| lo.cmplt(*b - 1e-4).all() && hi.cmpgt(*a + 1e-4).all())
    }

    /// Whether there is nothing at all where they stand.
    pub fn free(&self, l: &Level) -> bool {
        let (feet, head) = (self.pos.y + STEP * 1.6, self.pos.y + TALL);
        let up = self.pos + Vec3::Y * 0.02;
        self.overlap(l, up).is_none() && l.hulls().all(|(h, _)| h.push(self.pos.xz(), feet, head, HALF * 0.8).is_none())
    }

    /// Counts ticks from the second jump, starting at zero.
    pub fn second_jump(&self) -> Option<u32> {
        self.second.then(|| self.air - 6)
    }

    /// Returns true on the tick a jump starts.
    pub fn step(&mut self, l: &Level, stick: Vec2, jump: bool, held: bool) -> bool {
        self.let_go = self.let_go.saturating_sub(1);
        if self.grounded || self.grip.is_some() {
            self.kicked = Vec3::ZERO;
            self.second = false;
        }
        if let Some(g) = self.grip {
            return self.hang(l, g, stick, jump);
        }
        self.wall_age = self.wall_age.saturating_add(1);
        self.steer_lock = self.steer_lock.saturating_sub(1);
        self.air = if self.grounded { 0 } else { self.air + 1 };
        let spent = jump && self.jumps == 0 && self.air >= 6 && !self.on_wall();
        let past = held && self.vel.y < 0.0 && self.air > 12 && self.wall_age > 20;
        if self.wings.can && !self.grounded && !self.wings.on && (spent || past) {
            self.second = false;
            self.wings.on = true;
            self.fly(l, stick, held);
            return true;
        }
        if self.wings.on {
            self.fly(l, stick, held);
            return false;
        }
        let mut flat = self.vel.xz();
        let accel = if self.grounded { 48.0 } else { 28.0 } * DT;
        if self.steer_lock == 0 {
            let d = stick * RUN - flat;
            flat += d.clamp_length_max(accel);
        }
        if stick.length() > 0.2 && self.steer_lock == 0 {
            let turn = self.facing.angle_to(stick).clamp(-0.22, 0.22);
            self.facing = Vec2::from_angle(turn).rotate(self.facing).normalize();
        }
        (self.vel.x, self.vel.z) = (flat.x, flat.y);
        let mut jumped = false;
        if jump {
            jumped = true;
            if self.grounded || self.air < 6 {
                self.vel.y = JUMP;
            } else if self.on_wall() {
                self.second = false;
                self.vel = self.wall * WALL.x + Vec3::Y * WALL.y;
                self.facing = self.wall.xz();
                self.steer_lock = 9;
                self.wall_age = 99;
                // Between two walls that face each other you can go up for ever. Up one wall, or a corner,
                // you cannot.
                if self.kicked == Vec3::ZERO || self.kicked.dot(self.wall) < -0.5 {
                    self.jumps = 1;
                }
                self.kicked = self.wall;
            } else if self.jumps > 0 {
                self.jumps -= 1;
                self.second = true;
                self.vel.y = SECOND;
            } else {
                jumped = false;
            }
            if jumped {
                self.grounded = false;
                self.air = 6;
            }
        }
        // Letting go early makes a shorter jump.
        let pull = if self.vel.y > 0.0 && !held && self.steer_lock == 0 {
            GRAVITY * 1.9
        } else {
            GRAVITY
        };
        self.vel.y = (self.vel.y - pull * DT).max(-24.0);
        if self.on_wall() && self.vel.y < -2.4 {
            self.vel.y = -2.4;
        }
        self.carry(l, stick);
        if !self.grounded && !jumped && self.vel.y < 1.0 && self.let_go == 0 {
            self.grip = self.edge(l, stick);
            if self.grip.is_some() {
                (self.vel, self.wall_age, self.steer_lock) = (Vec3::ZERO, 99, 0);
            }
        }
        jumped
    }

    /// One tick of flying: along with the stick, up while jump is held, down when asked, and still otherwise.
    fn fly(&mut self, l: &Level, stick: Vec2, held: bool) {
        let room = self.wings.top - self.pos.y;
        let up = match () {
            _ if self.wings.sink => -FLY.y,
            // Gently to a stop below it, and back under it.
            _ if held || room < 0.0 => FLY.y.min(room * 2.0).max(-FLY.y),
            _ => 0.0,
        };
        // Each by itself, or a turn would take the strength to stop climbing.
        let along = (stick * FLY.x - self.vel.xz()).clamp_length_max(THRUST * DT);
        let lift = (up - self.vel.y).clamp(-THRUST * DT, THRUST * DT);
        self.vel += Vec3::new(along.x, lift, along.y);
        if stick.length() > 0.2 {
            let turn = self.facing.angle_to(stick).clamp(-0.12, 0.12);
            self.facing = Vec2::from_angle(turn).rotate(self.facing).normalize();
        }
        let from = self.pos;
        self.carry(l, stick);
        // Where there is nothing below, the level is over: slide along that as along a wall.
        if !self.above(l, self.pos) && self.above(l, from) {
            let to = self.pos;
            let ways = [Vec3::new(to.x, to.y, from.z), Vec3::new(from.x, to.y, to.z)];
            self.pos = ways.into_iter().find(|p| self.above(l, *p)).unwrap_or(from.with_y(to.y));
            for axis in [0, 2] {
                if self.pos[axis] != to[axis] {
                    self.vel[axis] = 0.0;
                }
            }
        }
        self.wings.on = !self.grounded;
    }

    /// Whether it may fly here: with something under it, and inside of where it goes.
    fn above(&self, l: &Level, p: Vec3) -> bool {
        let at = p.xz();
        let inside = |r: &(Vec2, Vec2)| at.cmpge(r.0).all() && at.cmple(r.1).all();
        if !self.wings.within.is_empty() && !self.wings.within.iter().any(inside) {
            return false;
        }
        let on = |a: &Vec3, b: &Vec3| at.cmpge(a.xz()).all() && at.cmple(b.xz()).all() && b.y <= p.y + STEP;
        l.floor(p).is_some()
            || l.boxes().any(|(a, b, _)| on(&a, &b))
            || l.hulls().any(|(h, _)| h.span(at).is_some_and(|s| s.1 <= p.y + STEP))
    }

    /// Go where the speed takes it, round and over what is in the way.
    fn carry(&mut self, l: &Level, stick: Vec2) {
        let from = self.pos;
        for axis in [0, 2] {
            let mut next = self.pos;
            next[axis] += self.vel[axis] * DT;
            let Some((a, b, kick)) = self.overlap(l, next) else {
                self.pos = next;
                continue;
            };
            let up = Vec3::new(next.x, b.y + 1e-3, next.z);
            if self.grounded && b.y - self.pos.y < STEP && self.overlap(l, up).is_none() {
                self.pos = up;
                continue;
            }
            let away = -self.vel[axis].signum();
            // Pull up over an edge that is just out of reach.
            let push = if axis == 0 { stick.x } else { stick.y };
            if !self.grounded
                && !self.wings.on
                && self.vel.y < 3.0
                && push * -away > 0.3
                && b.y - self.pos.y < 0.7
                && self.overlap(l, up).is_none()
            {
                self.vel.y = 7.9;
            }
            self.pos[axis] = if away < 0.0 { a[axis] - HALF - 1e-3 } else { b[axis] + HALF + 1e-3 };
            if kick && b.y > self.pos.y + 0.9 && b.y - a.y > KICK {
                self.wall = Vec3::ZERO;
                self.wall[axis] = away;
                self.wall_age = 0;
            }
            self.vel[axis] = 0.0;
        }
        self.around(l, from, stick);
        let mut next = self.pos + Vec3::Y * self.vel.y * DT;
        let was = self.grounded;
        self.grounded = false;
        if let Some((a, b, _)) = self.overlap(l, next) {
            if self.vel.y <= 0.0 {
                next.y = b.y;
                self.grounded = true;
                self.jumps = 1;
            } else {
                next.y = a.y - TALL - 1e-3;
            }
            self.vel.y = 0.0;
        } else if was && self.vel.y <= 0.0 {
            // Keep to the ground going down a step.
            let low = self.pos - Vec3::Y * STEP;
            if let Some((_, b, _)) = self.overlap(l, low) {
                next.y = b.y;
                self.grounded = true;
                self.vel.y = 0.0;
            }
        }
        if self.vel.y > 0.0 {
            // The underside of something that is not a box.
            let low = |h: &super::Hull| {
                h.span(next.xz())
                    .map(|s| s.0)
                    .filter(|y| (next.y + TALL * 0.6..next.y + TALL).contains(y))
            };
            if let Some(y) = l.hulls().filter_map(|(h, _)| low(h)).reduce(f32::min) {
                next.y = (y - TALL - 1e-3).max(self.pos.y);
                self.vel.y = 0.0;
            }
        }
        if self.vel.y <= 0.0
            && let Some(h) = l.floor(next)
            && (next.y <= h || was && !self.grounded && next.y - h < STEP)
        {
            next.y = h;
            self.vel.y = 0.0;
            self.grounded = true;
            self.jumps = 1;
        }
        self.pos = next;
    }

    /// Keep out of the sides of things that do not stand square, and slide along them.
    fn around(&mut self, l: &Level, from: Vec3, stick: Vec2) {
        let goal = self.pos;
        let steps = ((goal - from).xz().length() / 0.1).ceil().max(1.0);
        let step = (goal - from).xz() / steps;
        let mut at = from.xz();
        let mut touched = false;
        for _ in 0..steps as u32 {
            at += step;
            // Twice, for corners between two of them.
            for (h, kick) in l.hulls().chain(l.hulls()) {
                // What you can step up on is not in the way.
                let (near, _) = h.nearest(at);
                let in_from = |d: f32| h.span(near - (at - near).normalize_or_zero() * d);
                let low = [0.02, 0.15, HALF]
                    .iter()
                    .filter_map(|d| in_from(*d))
                    .any(|s| s.2 && s.1 < goal.y + STEP);
                if low {
                    continue;
                }
                let Some(out) = h.push(at, goal.y + 1e-3, goal.y + TALL, HALF) else {
                    continue;
                };
                touched = true;
                at += out;
                let away = out.normalize_or_zero();
                let into = self.vel.xz().dot(away).min(0.0);
                self.vel -= Vec3::new(away.x, 0.0, away.y) * into;
                if !self.grounded && !self.wings.on && self.vel.y < 3.0 && stick.dot(-away) > 0.3 && h.hi.y - goal.y < 0.7 {
                    self.vel.y = 7.9; // pull up over the edge
                }
                if kick && h.hi.y > goal.y + 0.9 && h.hi.y - h.lo.y > KICK {
                    self.wall = Vec3::new(away.x, 0.0, away.y);
                    self.wall_age = 0;
                }
            }
        }
        if !touched {
            return;
        }
        let to = Vec3::new(at.x, goal.y, at.y);
        // Caught between that and a box: stay.
        self.pos = if self.overlap(l, to).is_some() { from.with_y(goal.y) } else { to };
    }
}
