//! Everything that flashes, smokes or crackles. Events from the fight start effects here, the
//! fixed tick moves them, and each frame they are drawn into the [`batch`].

mod bubble;
mod hole;

use crate::rig::{Body, Cast, Rig};
use crate::{Happened, Match, Tick, Undone};
use bevy::prelude::*;
use dreamland_engine::fx::batch::{self, Batch};
use dreamland_engine::fx::sheet::{Cell, puff};
use dreamland_fight::fighter::{Cue, flat};
use dreamland_fight::{Action, Event, Fighter, Kind, Move};
use std::f32::consts::TAU;

pub fn plugin(app: &mut App) {
    app.add_plugins((bubble::plugin, hole::plugin))
        .init_resource::<Effects>()
        .add_systems(Startup, setup)
        .add_systems(FixedUpdate, collect.in_set(Tick).after(crate::tick))
        .add_systems(
            PostUpdate,
            (aim, shadows, (swings, draw, lights).run_if(resource_exists::<Match>))
                .chain()
                .before(batch::upload),
        )
        .add_systems(OnExit(crate::Screen::Fight), clear)
        .add_systems(OnExit(crate::Screen::Roam), clear)
        .add_systems(OnExit(crate::Screen::Story), clear);
}

/// One sprite with a life of its own.
#[derive(Clone, Copy)]
struct Bit {
    cell: Cell,
    at: Vec3,
    vel: Vec3,
    /// Speed kept each tick, and how fast it falls.
    drag: f32,
    fall: f32,
    size: (f32, f32),
    color: (LinearRgba, LinearRgba),
    roll: f32,
    spin: f32,
    age: f32,
    life: f32,
    kind: Kindof,
    toward: f32,
    /// Which event it came from, see [`Effects::of`].
    of: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kindof {
    Light,
    Smoke,
    /// Drawn out along its motion by this many ticks.
    Dash(f32),
    /// Lies across this direction.
    Flat(Vec3),
}

impl Default for Bit {
    fn default() -> Self {
        Self {
            cell: Cell::Glow,
            at: Vec3::ZERO,
            vel: Vec3::ZERO,
            drag: 0.9,
            fall: 0.0,
            size: (0.3, 0.3),
            color: (LinearRgba::WHITE, LinearRgba::NONE),
            roll: 0.0,
            spin: 0.0,
            age: 0.0,
            life: 12.0,
            kind: Kindof::Light,
            toward: 0.8,
            of: 0,
        }
    }
}

/// Lightning that keeps jumping for a moment.
struct Spark {
    at: Vec3,
    size: f32,
    age: u32,
    life: u32,
    seed: u32,
    of: u32,
}

/// One moment of a swing: tip, middle, and when.
type Moment = (Vec3, Vec3, f32);

#[derive(Default)]
struct Swing {
    limbs: [Vec<Moment>; 4],
    m: Option<Move>,
    /// Stops while the fighter is frozen, so the swing hangs in the air with them.
    clock: f32,
}

#[derive(Resource, Default)]
struct Effects {
    bits: Vec<Bit>,
    sparks: Vec<Spark>,
    /// Where each fighter has just flown.
    trails: [Vec<(Vec3, u32)>; 2],
    swings: [Swing; 2],
    /// Light thrown by the last hit: place, colour, strength.
    flash: (Vec3, LinearRgba, f32),
    tick: u32,
    rand: u32,
    /// Fought on soil, not stone.
    earth: bool,
    /// Counts events, and is 0 in between: whatever starts now belongs to that one.
    of: u32,
    /// Online, the last few of them, in case one of them never happened.
    recent: Vec<(u32, Event)>,
    /// The action and its frame that [`beats`] saw last.
    beat: [Option<(Action, u16)>; 2],
}

const BLUE: LinearRgba = LinearRgba::rgb(0.35, 1.7, 7.0);
const CORE: LinearRgba = LinearRgba::rgb(5.0, 8.0, 13.0);
const GOLD: LinearRgba = LinearRgba::rgb(8.0, 3.6, 0.8);
const HOT: LinearRgba = LinearRgba::rgb(9.0, 7.2, 4.6);
const PALE: LinearRgba = LinearRgba::rgb(0.75, 0.9, 1.15);
const DUST: LinearRgba = LinearRgba::new(0.50, 0.50, 0.54, 0.5);
const EARTH: LinearRgba = LinearRgba::new(0.52, 0.43, 0.29, 0.5);
const NONE: LinearRgba = LinearRgba::NONE;

fn clear_to(c: LinearRgba) -> LinearRgba {
    c.with_alpha(0.0)
}

/// Small deterministic noise, so an arc keeps its shape for a few ticks and then jumps.
struct Rand(u32);

impl Rand {
    fn new(a: u32, b: u32) -> Self {
        Self((a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B)) | 1)
    }
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
    fn dir(&mut self) -> Vec3 {
        Vec3::new(self.f() - 0.5, self.f() - 0.5, self.f() - 0.5).normalize_or(Vec3::Y)
    }
}

/// A jagged arc, thin at its ends, with a fork now and then.
fn arc(b: &mut Batch, r: &mut Rand, from: Vec3, to: Vec3, wild: f32, bright: f32) {
    let len = (to - from).length();
    let n = ((len * 14.0) as usize).clamp(6, 36);
    let (bow, side, turn) = (r.dir(), r.dir(), r.f() * 6.0);
    let mut points = vec![from];
    for i in 1..n {
        let t = i as f32 / n as f32;
        let sway = wild * len.min(2.5) * (1.0 - (2.0 * t - 1.0).powi(2)).sqrt();
        // A slow bend with small sharp kinks on it.
        let bend = (bow * (t * 7.0 + turn).sin() + side * (t * 11.0 + turn).cos()) * 0.55;
        points.push(from.lerp(to, t) + (bend + r.dir() * 0.6 * (0.3 + r.f())) * sway);
    }
    points.push(to);
    let mut lay = |points: &[Vec3], bright: f32, wide: f32| {
        let n = points.len() as f32 - 1.0;
        for (w, c) in [(0.085, BLUE * (0.30 * bright)), (0.02, CORE * bright)] {
            let line: Vec<_> = points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let t = i as f32 / n;
                    (*p, w * wide * (0.25 + 0.75 * (t * (1.0 - t) * 4.0).sqrt()), c)
                })
                .collect();
            b.ribbon(&line);
        }
    };
    lay(&points, bright, 1.0);
    if r.f() < 0.45 {
        let at = points[n / 2];
        let mid = at + r.dir() * len * 0.14;
        lay(&[at, mid, mid + r.dir() * len * 0.16], bright * 0.6, 0.6);
    }
}

#[derive(Component)]
struct GlowOf(usize);
#[derive(Component)]
struct FlashLight;

fn setup(mut commands: Commands) {
    for who in 0..2 {
        commands.spawn((
            GlowOf(who),
            PointLight {
                color: Color::srgb(0.3, 0.6, 1.0),
                intensity: 0.0,
                range: 14.0,
                ..default()
            },
            Transform::default(),
        ));
    }
    commands.spawn((
        FlashLight,
        PointLight {
            intensity: 0.0,
            range: 16.0,
            ..default()
        },
        Transform::default(),
    ));
}

impl Effects {
    fn r(&mut self) -> f32 {
        let mut r = Rand(self.rand | 1);
        let f = r.f();
        self.rand = r.0;
        f
    }

    fn dir(&mut self) -> Vec3 {
        let v = Vec3::new(self.r() - 0.5, self.r() - 0.5, self.r() - 0.5);
        v.normalize_or(Vec3::Y)
    }

    fn put(&mut self, b: Bit) {
        self.bits.push(Bit { of: self.of, ..b });
    }

    /// The moment of contact. `power` runs from 0 for a poke to 1 for a launch across the stage.
    fn hit(&mut self, at: Vec3, power: f32, away: Vec3, electric: bool, lag: u16) {
        let (tint, hot) = if electric { (BLUE, CORE) } else { (GOLD, HOT) };
        // A flash on the first frames, then thin points that hang while the fighters are frozen,
        // so you can see the blow itself.
        let hold = lag as f32 + 3.0;
        let size = 0.5 + power * 1.2;
        let roll = self.r() * TAU;
        self.put(Bit {
            cell: Cell::Burst,
            at,
            size: (size * 1.1, size * 0.7),
            color: (hot, clear_to(tint)),
            roll,
            life: 4.0,
            toward: 1.6,
            ..default()
        });
        self.put(Bit {
            cell: Cell::Burst,
            at,
            size: (size * 0.6, size * 1.7),
            color: (tint * 0.55, clear_to(tint * 0.12)),
            roll: roll + 0.7,
            spin: 0.015,
            life: hold,
            toward: 1.5,
            ..default()
        });
        self.put(Bit {
            at,
            size: (size * 0.9, size * 1.4),
            color: (tint * 0.4, NONE),
            life: hold * 0.7,
            ..default()
        });
        self.put(Bit {
            cell: Cell::Ring,
            at,
            size: (size * 0.3, size * (1.2 + power)),
            color: (tint * (0.25 + power * 0.3), NONE),
            life: 7.0 + power * 6.0,
            kind: if power > 0.45 { Kindof::Flat(away) } else { Kindof::Light },
            ..default()
        });
        for _ in 0..(7.0 + power * 22.0) as u32 {
            // Thrown out mostly the way the hit goes.
            let d = (self.dir() + away * 0.75).normalize_or(away);
            let speed = (0.09 + self.r() * 0.2) * (1.0 + power * 1.2);
            let life = 9.0 + self.r() * 13.0;
            self.put(Bit {
                cell: Cell::Streak,
                at: at + d * 0.15,
                vel: d * speed,
                drag: 0.88,
                fall: if electric { 0.0 } else { 0.005 },
                size: (0.028 + power * 0.02, 0.008),
                color: (hot, tint * 0.4),
                life,
                kind: Kindof::Dash(2.6),
                ..default()
            });
        }
        if electric {
            self.sparks.push(Spark {
                at,
                size: 0.6 + power * 1.1,
                age: 0,
                life: lag as u32 + 7,
                seed: self.tick,
                of: self.of,
            });
        }
        if power > 0.85 {
            // One that could end it: the light splits along the launch, and rings race after them.
            for (long, thick, c) in [(5.5, 0.30, tint * 0.9), (4.0, 0.10, hot)] {
                self.put(Bit {
                    cell: Cell::Streak,
                    at: at + away * 0.6,
                    vel: away * 0.05,
                    drag: 1.0,
                    size: (thick, 0.0),
                    color: (c, NONE),
                    life: hold + 4.0,
                    kind: Kindof::Dash(long * 9.0),
                    ..default()
                });
            }
            for k in 1..4 {
                let k = k as f32;
                self.ring(
                    at + away * (k * 0.75),
                    away,
                    (0.2, 2.3 - k * 0.45),
                    tint * (0.9 - k * 0.2),
                    12.0 + k * 4.0,
                );
            }
        }
        if power > 0.4 {
            for _ in 0..(power * 9.0) as u32 {
                let d = self.dir();
                self.smoke(at + d * 0.2, d * 0.05 + away * 0.04, (0.2, 0.75 + power * 0.4), 0.34, 26.0);
            }
        }
        self.flash = (at, if electric { BLUE } else { HOT }, 0.35 + power);
    }

    fn smoke(&mut self, at: Vec3, vel: Vec3, size: (f32, f32), thick: f32, life: f32) {
        let c = if self.earth { EARTH } else { DUST }.with_alpha(thick);
        let (i, roll, spin, k) = ((self.r() * 4.0) as u32, self.r() * TAU, (self.r() - 0.5) * 0.05, self.r());
        self.put(Bit {
            cell: puff(i),
            at,
            vel,
            drag: 0.9,
            fall: -0.0006,
            size,
            color: (c, clear_to(c)),
            roll,
            spin,
            life: life * (0.7 + 0.6 * k),
            kind: Kindof::Smoke,
            ..default()
        });
    }

    /// Dust kicked up along the floor. `along` pushes it one way, zero sends it all round.
    fn dust(&mut self, at: Vec3, along: Vec3, n: u32, size: f32) {
        for i in 0..n {
            let a = i as f32 / n as f32 * TAU + self.r() * 0.6;
            let round = Vec3::new(a.cos(), 0.0, a.sin());
            let d = if along == Vec3::ZERO { round } else { along + round * 0.35 };
            let speed = 0.05 + self.r() * 0.04;
            let lift = Vec3::Y * (0.004 + self.r() * 0.012);
            self.smoke(
                at + Vec3::Y * 0.08 + d * 0.15,
                d * speed * size.max(0.7) + lift,
                (0.12 * size, 0.42 * size),
                0.42,
                20.0,
            );
        }
    }

    fn ring(&mut self, at: Vec3, normal: Vec3, size: (f32, f32), color: LinearRgba, life: f32) {
        let roll = self.r() * TAU;
        self.put(Bit {
            cell: Cell::Ring,
            at,
            size,
            color: (color, NONE),
            life,
            roll,
            kind: Kindof::Flat(normal),
            ..default()
        });
    }

    fn glint(&mut self, at: Vec3, size: f32, color: LinearRgba) {
        self.put(Bit {
            cell: Cell::Star,
            at,
            size: (size, size * 0.25),
            color: (color, NONE),
            life: 14.0,
            spin: 0.05,
            toward: 0.6,
            ..default()
        });
    }

    fn burst(&mut self, at: Vec3, size: f32, life: u32) {
        self.sparks.push(Spark {
            at,
            size,
            age: 0,
            life,
            seed: self.tick,
            of: self.of,
        });
        self.put(Bit {
            at,
            size: (size * 0.8, size * 1.5),
            color: (BLUE * 0.5, NONE),
            life: life as f32,
            ..default()
        });
        self.flash = (at, BLUE, 0.4 + size * 0.3);
    }

    fn shatter(&mut self, at: Vec3) {
        self.put(Bit {
            cell: Cell::Burst,
            at,
            size: (2.2, 3.0),
            color: (CORE, NONE),
            life: 12.0,
            toward: 0.8,
            ..default()
        });
        self.ring(at, Vec3::Y, (0.6, 3.6), PALE * 2.0, 20.0);
        for _ in 0..46 {
            let d = self.dir();
            let (speed, roll, spin, size) = (0.08 + self.r() * 0.16, self.r() * TAU, self.r() - 0.5, 0.08 + self.r() * 0.16);
            self.put(Bit {
                cell: Cell::Shard,
                at: at + d * 0.9,
                vel: d * speed,
                drag: 0.95,
                fall: 0.004,
                size: (size, size * 0.6),
                color: (PALE * 2.4, PALE * 0.1),
                roll,
                spin,
                life: 30.0 + size * 120.0,
                ..default()
            });
        }
        self.flash = (at, CORE, 1.6);
    }

    /// Gone past the edge: a column of light back toward the stage.
    fn ko(&mut self, at: Vec3) {
        let to = (Vec3::Y * 2.0 - at).normalize_or(Vec3::Y);
        for i in 0..26 {
            let off = self.dir() * self.r() * 1.5;
            let (speed, wide) = (0.5 + self.r() * 0.9, 0.16 + self.r() * 0.5);
            let color = if i % 3 == 0 { CORE } else { BLUE };
            self.put(Bit {
                cell: Cell::Streak,
                at: at + off,
                vel: to * speed,
                drag: 0.95,
                size: (wide, 0.02),
                color: (color, NONE),
                life: 34.0 + i as f32,
                kind: Kindof::Dash(9.0),
                ..default()
            });
        }
        for (k, life) in [(5.0, 26.0), (8.0, 38.0)] {
            self.ring(at + to * 1.5, to, (0.5, k), BLUE * 0.8, life);
        }
        self.put(Bit {
            cell: Cell::Burst,
            at,
            size: (3.0, 7.0),
            color: (CORE, NONE),
            life: 30.0,
            ..default()
        });
        for _ in 0..14 {
            let d = self.dir();
            self.smoke(at + d, d * 0.12 + to * 0.2, (0.8, 3.0), 0.3, 50.0);
        }
        self.flash = (at + to * 2.0, CORE, 3.0);
    }
}

fn collect(m: Res<Match>, mut fx: ResMut<Effects>, mut happened: MessageReader<Happened>, mut undone: MessageReader<Undone>) {
    if m.paused {
        happened.clear();
        return;
    }
    let fx = &mut *fx;
    fx.earth = m.fight.fighters[0].arena.walled;
    fx.tick += 1;
    let tick = fx.tick;
    for Undone(e) in undone.read() {
        let Some(i) = fx.recent.iter().position(|r| r.1 == *e) else {
            continue;
        };
        let (of, _) = fx.recent.remove(i);
        fx.bits.retain(|b| b.of != of);
        fx.sparks.retain(|s| s.of != of);
        fx.flash.2 = 0.0;
    }
    let mut count = fx.recent.last().map_or(0, |r| r.0);
    for Happened(e) in happened.read() {
        if m.net.is_some() {
            count += 1;
            fx.of = count;
            fx.recent.push((count, *e));
        }
        match *e {
            Event::Hit {
                at,
                knock,
                damage,
                away,
                lag,
                electric,
                who,
                ..
            } => {
                let power = ((knock - 25.0) / 130.0).max((damage - 4.0) / 22.0).clamp(0.0, 1.0);
                fx.hit(at, power, away, electric, lag);
                let f = &m.fight.fighters[who];
                if f.grounded || f.pos.y < 0.05 {
                    fx.dust(f.pos, Vec3::ZERO, 4 + (power * 8.0) as u32, 0.8 + power);
                }
            }
            Event::Block { at, perfect, who } => {
                let normal = at - m.fight.fighters[who].centre();
                fx.ring(at, normal, (0.15, if perfect { 1.5 } else { 0.85 }), PALE * 1.6, 12.0);
                fx.glint(at, if perfect { 1.3 } else { 0.6 }, if perfect { CORE } else { PALE * 2.0 });
                for _ in 0..8 {
                    let d = (fx.dir() + normal.normalize_or(Vec3::Y)).normalize_or(Vec3::Y);
                    fx.put(Bit {
                        cell: Cell::Streak,
                        at,
                        vel: d * 0.14,
                        size: (0.022, 0.006),
                        color: (PALE * 4.0, NONE),
                        kind: Kindof::Dash(2.0),
                        ..default()
                    });
                }
            }
            Event::ShieldBreak { who } => fx.shatter(m.fight.fighters[who].centre()),
            Event::Ko { at, .. } => fx.ko(at),
            Event::Fizzle { at } => fx.burst(at, 0.5, 9),
            Event::Grab { who, .. } => fx.glint(m.fight.fighters[who].centre(), 0.7, PALE * 2.0),
            Event::Fighter { who, cue } => cued(fx, &m.fight.fighters[who], cue),
            _ => {}
        }
    }
    fx.of = 0;
    let old = fx.recent.len().saturating_sub(40);
    fx.recent.drain(..old);
    for b in &mut fx.bits {
        b.age += 1.0;
        b.at += b.vel;
        b.vel *= b.drag;
        b.vel.y -= b.fall;
        b.roll += b.spin;
    }
    fx.bits.retain(|b| b.age < b.life);
    fx.sparks.retain_mut(|s| {
        s.age += 1;
        s.age < s.life
    });
    fx.flash.2 *= 0.8;
    for (i, f) in m.fight.fighters.iter().enumerate() {
        if f.hitlag == 0 && !m.still() {
            moving(fx, i, f, tick);
            for frame in new_frames(fx.beat[i], (f.action, f.frame), m.back()) {
                beats(fx, f, frame);
            }
            fx.beat[i] = Some((f.action, f.frame));
        }
        fx.trails[i].retain(|(_, t)| tick - t < 26);
    }
}

fn cued(fx: &mut Effects, f: &Fighter, cue: Cue) {
    let ahead = Vec3::new(f.facing.x, 0.0, f.facing.y);
    let blue = f.uses_energy();
    match cue {
        Cue::Discharge(spent) => {
            let size = 1.1 + spent * 0.03;
            fx.burst(f.centre(), size, 17);
            fx.ring(f.centre(), Vec3::Y, (0.3, size * 1.7), BLUE, 16.0);
            fx.ring(f.centre(), Vec3::X, (0.3, size * 1.4), BLUE * 0.5, 14.0);
        }
        Cue::FlyStart => {
            fx.burst(f.pos + Vec3::Y * 0.4, 0.8, 10);
            fx.ring(f.pos + Vec3::Y * 0.1, Vec3::Y, (0.2, 1.8), BLUE * 0.8, 16.0);
        }
        Cue::Blackout { over } => {
            if over {
                fx.burst(f.centre(), 2.2, 26);
            }
            fx.dust(f.pos, Vec3::ZERO, 6, 1.0);
        }
        Cue::Spent => {
            let top = f.pos + Vec3::Y * 1.75;
            for _ in 0..9 {
                let d = fx.dir();
                fx.smoke(top + d * 0.15, d * 0.02, (0.2, 0.7), 0.6, 40.0);
            }
            fx.glint(top, 1.0, GOLD * 1.5);
        }
        Cue::Rested => {
            fx.dust(f.pos, Vec3::ZERO, 8, 1.0);
            fx.ring(f.pos + Vec3::Y * 1.75, Vec3::Y, (0.3, 1.6), PALE, 18.0);
        }
        Cue::Dash => fx.dust(f.pos, -ahead, 5, 1.0),
        Cue::Brake => fx.dust(f.pos, f.vel * 20.0, 5, 0.9),
        Cue::Jump => fx.dust(f.pos, Vec3::ZERO, 7, 0.8),
        Cue::Land => fx.dust(f.pos, Vec3::ZERO, 8, if matches!(f.action, Action::Down) { 1.6 } else { 0.85 }),
        Cue::Tech => {
            fx.dust(f.pos, Vec3::ZERO, 8, 1.0);
            fx.ring(f.pos + Vec3::Y * 0.05, Vec3::Y, (0.2, 1.5), PALE * 1.5, 14.0);
            fx.glint(f.centre(), 1.0, PALE * 3.0);
        }
        Cue::AirJump => {
            let c = if blue { BLUE * 0.8 } else { PALE };
            fx.ring(f.pos + Vec3::Y * 0.1, Vec3::Y, (0.15, 1.2), c, 14.0);
            fx.ring(f.pos - Vec3::Y * 0.1, Vec3::Y, (0.1, 0.7), c * 0.6, 18.0);
            // One of those that take energy.
            if f.kind == Kind::Ball && f.air_jumps + 2 < f.stats().air_jumps {
                fx.burst(f.pos + Vec3::Y * 0.15, 0.7, 9);
                fx.ring(f.pos + Vec3::Y * 0.05, Vec3::Y, (0.2, 1.6), BLUE, 14.0);
            }
        }
        Cue::Warp => {
            let at = f.local(Vec3::new(0.0, 0.85, 1.0), f.pos);
            fx.ring(at, ahead, (1.3, 0.2), BLUE, 12.0);
            fx.glint(at, 1.3, CORE);
        }
        // Down like a hammer.
        Cue::Slam => {
            let at = f.pos + Vec3::Y * 0.1;
            fx.burst(at, 1.6, 18);
            fx.ring(at, Vec3::Y, (0.3, 2.6), BLUE, 16.0);
            fx.ring(at, Vec3::Y, (0.2, 1.7), PALE, 20.0);
            fx.dust(f.pos, Vec3::ZERO, 14, 1.7);
        }
        // Slipped out of a long move: a pale ring left where it had hold of him.
        Cue::Slip => {
            fx.ring(f.centre(), f.vel, (0.3, 1.5), PALE * 1.6, 14.0);
            fx.glint(f.centre(), 0.9, PALE * 3.0);
        }
        Cue::FastFall => fx.glint(f.centre(), 0.55, PALE * 2.0),
        Cue::Dodge if f.grounded => fx.dust(f.pos, Vec3::ZERO, 4, 0.7),
        // The aerial finds nothing.
        Cue::NoSignal => {
            let top = f.pos + Vec3::Y * 1.45;
            fx.ring(top, Vec3::Y, (0.1, 0.8), PALE, 12.0);
            fx.glint(top, 0.7, GOLD * 1.5);
        }
        Cue::Fire => {
            let at = f.local(Vec3::new(0.05, 1.4, 1.0), f.pos);
            fx.burst(at, 0.5, 8);
            fx.ring(at, ahead, (0.1, 0.8), BLUE, 12.0);
        }
        Cue::Swing(Move::Rush | Move::Rise) if blue => fx.burst(f.centre(), 0.9, 10),
        _ => {}
    }
}

/// What a fighter leaves behind by moving.
fn moving(fx: &mut Effects, i: usize, f: &Fighter, tick: u32) {
    let speed = (f.vel + f.knock).length();
    // Its leaves smoke as they tire, and until they are rested.
    if f.kind == Kind::Flyer && (f.spent || f.lift < 25.0) && tick.is_multiple_of(if f.spent { 9 } else { 5 }) {
        let off = fx.dir() * 0.12;
        fx.smoke(f.pos + Vec3::Y * 1.75 + off, Vec3::Y * 0.02, (0.12, 0.45), 0.4, 36.0);
    }
    match f.action {
        Action::Hurt { tumble, .. } if tumble && !f.grounded && speed > 0.13 => {
            // Smoke along the launch, thicker the faster.
            let n = 1 + (speed * 4.0) as u32;
            for k in 0..n {
                let at = f.centre() - (f.vel + f.knock) * (k as f32 / n as f32);
                let off = fx.dir() * 0.16;
                fx.smoke(at + off, off * 0.06, (0.24, 0.5 + speed), (speed * 1.5).min(0.62), 34.0);
            }
            if speed > 0.4 && tick.is_multiple_of(3) {
                fx.ring(f.centre(), f.knock, (0.3, 1.3), PALE * 0.7, 14.0);
            }
        }
        Action::Hurt { .. } if f.grounded && speed > 0.05 && tick.is_multiple_of(2) => {
            fx.dust(f.pos, Vec3::ZERO, 1, 0.8);
        }
        // The floor gives up its dust to the wormhole.
        Action::Attack { m: Move::Bolt, .. } if f.grounded && tick.is_multiple_of(4) && dreamland_fight::ball::mouth(f).is_some() => {
            let ahead = Vec3::new(f.facing.x, 0.0, f.facing.y);
            let far = 1.8 + 2.0 * fx.dir().x.abs();
            fx.dust(f.pos + ahead * far, -ahead, 1, 1.0);
        }
        Action::Attack { m, .. } if charge_glow(f, m) && tick.is_multiple_of(3) => {
            // Drawn in toward the fighter.
            let d = fx.dir();
            let color = if f.uses_energy() { BLUE } else { GOLD * 0.6 };
            fx.put(Bit {
                cell: Cell::Streak,
                at: f.centre() + d * 1.5,
                vel: -d * 0.11,
                drag: 1.0,
                size: (0.02, 0.03),
                color: (color * 0.2, color),
                kind: Kindof::Dash(3.0),
                ..default()
            });
        }
        _ => {}
    }
    let electric = matches!(
        f.action,
        Action::Fly
            | Action::Attack {
                m: Move::Rush | Move::Rise | Move::SkyLance | Move::SkyDrop | Move::SkyArc,
                ..
            }
    ) && f.uses_energy()
        || f.kind == Kind::Ball && matches!(f.action, Action::Attack { m: Move::Discharge, .. }) && f.frame > 9;
    if electric {
        fx.trails[i].push((f.centre() - Vec3::Y * 0.2, tick));
    }
}

/// The frames of an action that were not on screen yet. Mostly this is the one we are on. Online, a
/// rollback can put us a few frames into something new, or back into what we have seen.
fn new_frames(seen: Option<(Action, u16)>, now: (Action, u16), back: u32) -> std::ops::RangeInclusive<u16> {
    let back = back.min(16) as u16;
    match seen {
        Some((a, last)) if a == now.0 && back > 0 && last.abs_diff(now.1) <= back + 1 => last + 1..=now.1,
        _ => now.1.saturating_sub(back)..=now.1,
    }
}

/// What comes at a certain frame of an action.
fn beats(fx: &mut Effects, f: &Fighter, frame: u16) {
    match f.action {
        Action::Attack { m: Move::Rise, .. } if f.kind == Kind::Ball => match frame {
            6 => {
                fx.burst(f.pos + Vec3::Y * 0.3, 1.3, 16);
                fx.ring(f.pos + Vec3::Y * 0.08, Vec3::Y, (0.2, 2.2), BLUE, 16.0);
            }
            9 | 12 | 15 => fx.ring(f.centre() - f.vel * 2.0, f.vel, (0.4, 1.2), BLUE * 0.7, 12.0),
            // The moment it hangs up there says what is coming.
            dreamland_fight::ball::TOP => fx.glint(f.centre(), 1.8, CORE),
            dreamland_fight::ball::DROPS => fx.ring(f.centre(), Vec3::Y, (0.5, 1.9), BLUE, 13.0),
            _ => {}
        },
        // Lightning carries him up: a strike where he stood, rings on the way, a burst at the top.
        Action::Attack { m: Move::Rise, .. } if f.uses_energy() => match frame {
            5 => {
                fx.burst(f.pos + Vec3::Y * 0.3, 1.3, 16);
                fx.ring(f.pos + Vec3::Y * 0.08, Vec3::Y, (0.2, 2.2), BLUE, 16.0);
                fx.glint(f.pos + Vec3::Y * 0.4, 1.4, CORE);
            }
            8 | 11 | 14 => fx.ring(f.centre() - f.vel * 2.0, f.vel, (0.35, 1.0), BLUE * 0.7, 12.0),
            18 => {
                fx.burst(f.centre(), 2.0, 20);
                fx.ring(f.centre(), Vec3::Y, (0.3, 2.4), BLUE, 15.0);
                fx.glint(f.centre(), 1.7, CORE);
            }
            _ => {}
        },
        // The palms slap the floor, and the legs cut a ring over it.
        Action::Attack { m: Move::UpTilt, .. } if f.kind == Kind::Third && frame == 5 => fx.dust(f.pos, Vec3::ZERO, 4, 0.8),
        Action::Attack { m: Move::UpTilt, .. } if f.kind == Kind::Third && matches!(frame, 7 | 11) => {
            let last = frame == 11;
            fx.ring(
                f.pos + Vec3::Y * 1.75,
                Vec3::Y,
                (0.5, if last { 1.5 } else { 1.1 }),
                BLUE * 0.8,
                12.0,
            );
            if last {
                fx.burst(f.pos + Vec3::Y * 1.8, 1.0, 10);
            }
        }
        Action::Attack { m: Move::SkySpin, .. } if matches!(frame, 4 | 10 | 16) => {
            fx.ring(
                f.centre() + Vec3::Y * 0.3,
                Vec3::Y,
                (0.4, 1.5 + frame as f32 * 0.03),
                BLUE * 0.8,
                12.0,
            );
        }
        Action::Attack { m: Move::SkyLance, .. } if frame == 5 => {
            fx.ring(f.centre(), f.vel, (0.25, 1.7), BLUE, 14.0);
            fx.burst(f.centre(), 0.9, 10);
        }
        Action::Attack { m: Move::SkyDrop, .. } if frame == 9 => {
            fx.ring(f.centre(), Vec3::Y, (0.25, 1.6), BLUE, 14.0);
            fx.burst(f.centre(), 0.9, 10);
        }
        Action::Run if frame % 11 == 5 => {
            let back = -Vec3::new(f.facing.x, 0.0, f.facing.y);
            fx.dust(f.pos, back, 2, 0.7);
        }
        Action::Skid | Action::RunTurn { .. } if frame % 3 == 1 => {
            let ahead = Vec3::new(f.facing.x, 0.0, f.facing.y);
            fx.dust(f.pos + ahead * 0.3, ahead, 2, 0.8);
        }
        Action::Land { lag } if lag > 9 && frame < 7 && flat(f.vel).length() > 0.08 && frame.is_multiple_of(2) => {
            fx.dust(f.pos, Vec3::ZERO, 2, 0.7); // wavedash
        }
        _ => {}
    }
}

/// Around the electric hits of a move that is not a special.
fn sparking(f: &Fighter) -> bool {
    let Some((m, d)) = f.move_data().filter(|_| f.uses_energy()) else {
        return false;
    };
    let mut live = d.hits.iter().filter(|h| h.electric).map(|h| h.frames);
    let special = matches!(m, Move::Bolt | Move::Rush | Move::Rise | Move::Discharge);
    !special && live.any(|(from, to)| (from.saturating_sub(8)..=to + 4).contains(&f.frame))
}

fn charge_glow(f: &Fighter, m: Move) -> bool {
    f.charge > 0 && f.hit_groups == 0 && f.move_data().is_some_and(|(_, d)| f.frame <= d.charge_at) && m != Move::Bolt
}

#[allow(clippy::type_complexity)]
fn clear(mut fx: ResMut<Effects>, mut l: Query<&mut PointLight, Or<(With<GlowOf>, With<FlashLight>)>>) {
    *fx = default();
    l.iter_mut().for_each(|mut l| l.intensity = 0.0);
}

fn aim(mut b: ResMut<Batch>, cam: Single<&Transform, With<Camera3d>>) {
    b.look_from(&cam);
}

fn shadows(cast: Res<Cast>, mut batch: ResMut<Batch>, rigs: Query<(&Body, &Rig, &Transform, &Visibility)>) {
    for (body, rig, root, visibility) in &rigs {
        let Some(a) = cast.actors.get(body.who) else { continue };
        if *visibility == Visibility::Hidden {
            continue;
        }
        let at = root.translation;
        let stage = &a.f.arena;
        let floor = if a.live {
            stage.floor(at)
        } else if a.f.grounded {
            at.y
        } else {
            continue;
        };
        let height = at.y - floor;
        if !(-0.05..4.0).contains(&height) {
            continue;
        }
        let tangent = |v: Vec3| v.with_y(flat(v).dot(a.slope));
        let right = tangent(*root.right());
        let ahead = tangent(*root.forward());
        let mut shade = |p: Vec3, width: f32, length: f32, opacity: f32| {
            // Keep the shade inside the edge of the surface it falls on.
            let gap = if !a.live || stage.walled {
                length
            } else if floor == 0.0 {
                stage.radius - flat(p).length()
            } else {
                stage
                    .platforms
                    .iter()
                    .filter(|d| d.at.y == floor)
                    .map(|d| d.radius - flat(p - d.at).length())
                    .fold(0.0, f32::max)
            };
            if gap > 0.0 {
                let scale = (gap / length).min(1.0);
                let center = at.with_y(floor + 0.012) + tangent(p - at);
                batch.shadow(
                    center,
                    right * width * scale,
                    ahead * length * scale,
                    opacity * root.scale.y.min(1.0),
                );
            }
        };
        let spread = 1.0 + height * 0.15;
        shade(at, 0.83 * spread, 1.02 * spread, 0.42 * (1.0 - height * 0.25) / spread);
        for (toe, _) in rig.tips[2..].iter().flatten() {
            let lift = toe.y - floor - flat(*toe - at).dot(a.slope);
            if lift < 0.22 {
                shade(*toe - ahead * 0.10, 0.25, 0.44, 0.64 * (1.0 - lift.max(0.0) / 0.22));
            }
        }
    }
}

/// Which limbs do the hitting: left and right hand, left and right foot.
fn limbs(kind: Kind, m: Move) -> [bool; 4] {
    use Move::*;
    const L: bool = true;
    const O: bool = false;
    if kind == Kind::Ball {
        // Mostly it hits with all of itself.
        return match m {
            Jab1 => [L, O, O, O],
            Jab2 | DownTilt => [O, L, O, O],
            Jab3 | DownSmash => [L, L, O, O],
            ForwardTilt => [O, O, O, L],
            Bair => [O, O, L, L],
            _ => [O; 4],
        };
    }
    if kind != Kind::Third {
        return match m {
            Jab1 | Bair => [O, O, L, O],
            ForwardSmash | Rush | Dair => [O, O, L, L],
            UpTilt | UpSmash | Rise | Uair => [O; 4],
            _ => [O, O, O, L],
        };
    }
    match m {
        Jab1 => [L, O, O, O],
        Jab2 | UpSmash | ForwardSmash | Rise | DashAttack => [O, L, O, O],
        Jab3 | Fair => [L, L, O, O],
        ForwardTilt | DownTilt | DownSmash => [O, O, O, L],
        UpTilt => [O, O, L, L],
        Nair | Bair => [O, O, L, O],
        Uair | Dair | SkyArc => [O, O, L, L],
        SkySpin => [L, L, O, O],
        SkyLance => [O, L, O, O],
        SkyDrop => [O, O, O, L],
        Bolt | Rush | Discharge => [O; 4],
    }
}

/// Follow the limbs of anyone attacking and draw the air they cut.
fn swings(m: Res<Match>, time: Res<Time>, mut fx: ResMut<Effects>, mut batch: ResMut<Batch>, rigs: Query<(&Body, &Rig)>) {
    const KEEP: f32 = 7.5;
    for (b, rig) in &rigs {
        let Some(f) = m.fight.fighters.get(b.who) else { continue };
        let s = &mut fx.swings[b.who];
        if f.hitlag == 0 && !m.still() {
            s.clock += time.delta_secs() * 60.0;
        }
        let now = s.clock;
        let data = f.move_data();
        if data.map(|d| d.0) != s.m {
            s.m = data.map(|d| d.0);
            for line in &mut s.limbs {
                line.clear();
            }
        }
        for l in &mut s.limbs {
            l.retain(|p| now - p.2 < KEEP);
        }
        let Some((mv, d)) = data else { continue };
        let first = d.hits.first().map_or(99, |h| h.frames.0) as f32;
        let last = d.hits.iter().map(|h| h.frames.1).max().unwrap_or(0) as f32;
        let live = (first - 3.0..=last + 2.0).contains(&(f.frame as f32));
        let electric = f.uses_energy() && d.hits.iter().any(|h| h.electric);
        let strong = matches!(mv, Move::ForwardSmash | Move::UpSmash | Move::DownSmash);
        let tint = if electric {
            BLUE * if strong || mv == Move::UpTilt { 0.75 } else { 0.55 }
        } else {
            PALE * match mv {
                Move::ForwardTilt => 0.95,
                _ if strong => 0.62,
                _ => 0.36,
            }
        };
        if mv == Move::UpTilt
            && electric
            && live
            && f.kind == Kind::Third
            && let [_, _, Some((a, _)), Some((z, _))] = rig.tips
        {
            // It jumps between his feet, over the ones it is meant for.
            let mut r = Rand::new((now * 0.5) as u32, 60 + b.who as u32);
            arc(&mut batch, &mut r, a, z, 0.3, 1.4);
        }
        for (i, on) in limbs(f.kind, mv).into_iter().enumerate() {
            let Some((tip, mid)) = rig.tips[i] else { continue };
            let line = &mut s.limbs[i];
            // Two points for each tick are plenty, however many pictures there are. The last one keeps up.
            if on && live && !m.still() {
                if line.len() > 1 && now - line[line.len() - 2].2 < 0.5 {
                    line.pop();
                }
                if let Some(end) = line.last_mut()
                    && end.2 == now
                {
                    *end = (tip, mid, now);
                } else {
                    line.push((tip, mid, now));
                }
            }
            if line.len() < 2 {
                continue;
            }
            // Round the corners between frames.
            let mut sheet = Vec::with_capacity(4 * (line.len() - 1) + 1);
            let mut sweep = |a: Vec3, b: Vec3, t: f32| {
                let fade = (1.0 - (now - t) / KEEP).clamp(0.0, 1.0);
                let edge = a + (a - b) * 0.09;
                sheet.push((edge, edge.lerp(b, fade * 0.82), tint * (fade * fade)));
            };
            for k in 0..line.len() - 1 {
                let at = |j: isize| line[(k as isize + j).clamp(0, line.len() as isize - 1) as usize];
                let (p0, p1, p2, p3) = (at(-1), at(0), at(1), at(2));
                for step in 0..4 {
                    let t = step as f32 / 4.0;
                    let curve = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
                        0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
                    };
                    sweep(
                        curve(p0.0, p1.0, p2.0, p3.0),
                        curve(p0.1, p1.1, p2.1, p3.1),
                        p1.2 + (p2.2 - p1.2) * t,
                    );
                }
            }
            let (end, joint, tick) = line[line.len() - 1];
            sweep(end, joint, tick);
            batch.swoosh(&sheet);
            if electric && live {
                // Lightning torn off the edge of the swing.
                let mut r = Rand::new((now * 0.5) as u32, 40 + i as u32 + b.who as u32 * 4);
                let (a, z) = (line[line.len().saturating_sub(3)].0, line[line.len() - 1].0);
                for _ in 0..2 {
                    let off = r.dir() * 0.12;
                    arc(&mut batch, &mut r, a + off, z, 0.3, 1.1);
                }
            }
        }
    }
}

fn draw(m: Res<Match>, fx: Res<Effects>, between: Res<crate::pace::Between>, rigs: Query<(&Body, &Rig)>, mut b: ResMut<Batch>) {
    let b = &mut *b;
    let k = if m.paused { 0.0 } else { between.0 };
    let beat = fx.tick / 3;
    for bit in &fx.bits {
        let t = ((bit.age + k) / bit.life).min(1.0);
        let grow = 1.0 - (1.0 - t) * (1.0 - t);
        let size = bit.size.0 + (bit.size.1 - bit.size.0) * grow;
        let color = bit.color.0.mix(&bit.color.1, t);
        let at = bit.at + bit.vel * k;
        match bit.kind {
            Kindof::Light => b.sprite(bit.cell, at, size, bit.roll, color, bit.toward),
            Kindof::Smoke => b.smoke(bit.cell, at, size, bit.roll, color),
            Kindof::Dash(long) => b.streak(bit.cell, at - bit.vel * long, at + bit.vel * long * 0.4, size, color * 0.6, color),
            Kindof::Flat(n) => b.flat(bit.cell, at, n, size, bit.roll, color),
        }
    }
    for s in &fx.sparks {
        let t = s.age as f32 / s.life as f32;
        let bright = (1.0 - t) * 1.2;
        let mut r = Rand::new(s.seed ^ (s.age / 2), 11);
        for _ in 0..(5.0 + s.size * 4.0) as u32 {
            let d = r.dir();
            let reach = s.size * (0.5 + 0.6 * t.sqrt()) * (0.6 + 0.5 * r.f());
            let bend = (d + r.dir() * 0.7).normalize_or(d);
            arc(b, &mut r, s.at + d * reach * 0.2, s.at + bend * reach, 0.2, bright);
        }
    }
    for (body, rig) in &rigs {
        let Some(f) = m.fight.fighters.get(body.who) else { continue };
        if rig.joints.is_empty() || f.action == Action::Out {
            continue;
        }
        crackle(b, f, rig, beat, body.who as u32, &m);
        if f.action == Action::Respawn {
            let pulse = 0.8 + 0.2 * (fx.tick as f32 * 0.12).sin();
            b.flat(Cell::Glow, f.pos, Vec3::Y, 1.7, 0.0, BLUE * 0.4 * pulse);
            b.flat(Cell::Ring, f.pos, Vec3::Y, 1.15, 0.0, CORE * 0.6 * pulse);
            b.flat(Cell::Shock, f.pos, Vec3::Y, 1.0, fx.tick as f32 * 0.03, BLUE * 0.5);
        }
    }
    for (i, trail) in fx.trails.iter().enumerate() {
        for strand in 0..3u32 {
            let mut line = vec![];
            for (n, (p, t)) in trail.iter().enumerate() {
                if n > 0 && (t - trail[n - 1].1 > 1 || p.distance(trail[n - 1].0) > 2.0) {
                    b.ribbon(&line);
                    line.clear();
                }
                let fade = 1.0 - (fx.tick - t) as f32 / 26.0;
                let wob = Rand::new(*t, strand * 7 + i as u32 * 91 + beat).dir() * (0.03 + 0.2 * (1.0 - fade));
                line.push(if strand == 0 {
                    (*p, 0.3 * fade, BLUE * (0.28 * fade))
                } else {
                    (*p + wob, 0.03 * fade, CORE * (0.5 * fade * fade))
                });
            }
            if line.len() > 1 {
                b.ribbon(&line);
            }
        }
    }
    for (i, f) in m.fight.fighters.iter().enumerate() {
        if let Some((at, open, way)) = hole::inward(f, k - 1.0) {
            draught(b, at, way, open, fx.tick as f32 + k, i as u32);
        }
    }
    for p in &m.fight.bolts {
        let mut r = Rand::new(beat, 5);
        let at = p.pos + p.vel * k;
        if p.wave {
            wave(b, &mut r, at, p.vel, (p.life as f32 / 6.0).min(1.0));
            continue;
        }
        let back = -p.vel.normalize_or_zero();
        b.streak(Cell::Streak, at + back * 2.4, at - back * 1.2, 0.34, NONE, BLUE);
        b.sprite(Cell::Glow, at, 0.95, 0.0, BLUE * 0.7, 0.1);
        b.sprite(Cell::Glow, at, 0.36, 0.0, CORE * 1.4, 0.15);
        b.sprite(Cell::Star, at, 0.9, fx.tick as f32 * 0.2, CORE * 0.5, 0.2);
        for _ in 0..3 {
            let d = (r.dir() + back * 0.8) * 0.75;
            arc(b, &mut r, at, at + d, 0.28, 0.9);
        }
    }
}

/// Air on its way into a wormhole: thin streaks from all over in front of it, faster the closer.
fn draught(b: &mut Batch, at: Vec3, way: Vec3, open: f32, tick: f32, seed: u32) {
    const LINES: u32 = 16;
    const LONG: f32 = 26.0;
    let side = way.cross(Vec3::Y).normalize_or(Vec3::X);
    for n in 0..LINES {
        let age = tick / LONG + n as f32 / LINES as f32;
        let mut r = Rand::new(age.floor() as u32, seed * 100 + n);
        let (far, turn, wide) = (2.0 + 2.4 * r.f(), r.f() * std::f32::consts::TAU, 0.25 + 1.1 * r.f());
        let along = |t: f32| {
            let left = 1.0 - t * t;
            let turn = turn + 2.6 * t * t;
            at + way * (far * left) + (side * turn.cos() + Vec3::Y * turn.sin()) * (wide * left.max(0.12))
        };
        let t = age.fract();
        let bright = open * (t * 4.0).min(1.0) * (0.25 + 0.75 * t);
        b.streak(
            Cell::Streak,
            along((t - 0.13).max(0.0)),
            along(t),
            0.04,
            NONE,
            PALE.mix(&BLUE, t) * (1.3 * bright),
        );
    }
    let mut r = Rand::new(tick as u32 / 3, 70 + seed);
    for _ in 0..3 {
        let turn = r.f() * std::f32::consts::TAU;
        let on = |turn: f32, wide: f32| at + (side * turn.cos() + Vec3::Y * turn.sin()) * wide * open;
        let (from, to) = (on(turn, 0.55), on(turn + 0.9, 0.8 + 0.4 * r.f()));
        arc(b, &mut r, from, to, 0.25, 0.9);
    }
}

/// A crest of lightning that runs along the floor.
fn wave(b: &mut Batch, r: &mut Rand, at: Vec3, vel: Vec3, left: f32) {
    let ahead = vel.normalize_or(Vec3::X);
    let side = ahead.cross(Vec3::Y);
    let floor = at - Vec3::Y * 0.3;
    b.flat(Cell::Glow, floor, Vec3::Y, 1.5, 0.0, BLUE * (0.7 * left));
    b.sprite(Cell::Glow, at, 0.8, 0.0, BLUE * (0.6 * left), 0.1);
    b.streak(Cell::Streak, floor - ahead * 2.2, floor + ahead * 0.5, 0.3, NONE, BLUE * left);
    for n in 0..5 {
        let foot = floor + side * (n as f32 - 2.0) * 0.26 - ahead * (0.12 * (n as f32 - 2.0).abs());
        // It leans the way it runs, like water about to break.
        let top = foot + (Vec3::Y * (0.75 + 0.35 * r.f()) + ahead * 0.35 + r.dir() * 0.12) * (0.4 + 0.6 * left);
        arc(b, r, foot, top, 0.22, 1.2 * left);
        let tail = foot - ahead * (0.4 + 0.5 * r.f());
        arc(b, r, foot, tail, 0.2, 0.7 * left);
    }
}

/// Electricity over a body: the hero's own, or somebody else's from an electric hit.
fn crackle(b: &mut Batch, f: &Fighter, rig: &Rig, beat: u32, seed: u32, m: &Match) {
    let shocked = f.hitlag > 0 && m.shocked[seed as usize % 2] && matches!(f.action, Action::Hurt { .. });
    let (arcs, bright) = match f.action {
        _ if shocked => (11, 1.3),
        _ if !f.uses_energy() => (0, 0.0),
        Action::Fly => (6, 1.0),
        Action::Attack {
            m: Move::Rush | Move::Rise | Move::Discharge,
            ..
        } => (8, 1.2),
        Action::Attack { m, .. } if m.sky() => (6, 1.1),
        Action::Attack { m: Move::Bolt, .. } => (3, 1.0),
        Action::Attack { .. } if f.charge > 0 => (4, 1.0),
        // Gathering in his hands and feet before an electric blow, gone soon after it.
        Action::Attack { .. } if sparking(f) => (3, 1.1),
        Action::Blackout { over: true } => (5, 0.7),
        _ if f.energy > 85.0 => (4, 0.8),
        _ if f.energy > 65.0 && beat.is_multiple_of(5) => (1, 0.5),
        _ => (0, 0.0),
    };
    // Every tick when shocked, or it would look frozen too.
    let beat = if shocked { beat.wrapping_add(f.hitlag as u32 / 2) } else { beat };
    let mut r = Rand::new(beat, 17 + seed);
    for _ in 0..arcs {
        let n = rig.joints.len();
        let i = (r.f() * n as f32) as usize % n;
        // Short hops along the body, not webs across it.
        let a = rig.joints[i] + r.dir() * 0.13;
        let near = (0..6)
            .map(|_| rig.joints[(r.f() * n as f32) as usize % n])
            .filter(|p| p.distance(a) > 0.25)
            .min_by(|x, y| x.distance(a).total_cmp(&y.distance(a)));
        if let Some(c) = near {
            let c = c + r.dir() * 0.13;
            arc(b, &mut r, a, c, 0.2, bright);
        }
    }
    if arcs > 0 && !shocked {
        // Lit gloves, or whatever he hits with.
        let used = f.move_data().map_or([false; 4], |(m, _)| limbs(f.kind, m));
        let strikes = sparking(f) && used.contains(&true);
        for (i, tip) in rig.tips.iter().enumerate() {
            let Some((end, _)) = tip else { continue };
            if strikes && used[i] {
                b.sprite(Cell::Glow, *end, 0.3, 0.0, BLUE * 0.55, 0.12);
                b.sprite(Cell::Glow, *end, 0.13, 0.0, CORE * 0.55, 0.15);
            } else if !strikes && i < 2 {
                b.sprite(Cell::Glow, *end, 0.24, 0.0, BLUE * (0.4 * bright), 0.1);
            }
        }
    }
    if f.action == Action::Fly && f.uses_energy() {
        // Thrust: arcs torn off behind and below, from the feet.
        let back = (Vec3::NEG_Y * 0.9 - f.vel * 5.0).normalize_or(Vec3::NEG_Y);
        for (foot, _) in rig.tips.iter().skip(2).flatten() {
            b.sprite(Cell::Glow, *foot, 0.32, 0.0, BLUE * 0.6, 0.0);
            b.streak(Cell::Streak, *foot - back * 0.3, *foot + back * 1.1, 0.13, CORE * 0.5, NONE);
            let to = *foot + (back + r.dir() * 0.4) * (0.6 + 0.7 * r.f());
            arc(b, &mut r, *foot, to, 0.18, 0.9);
        }
    }
}

/// Electricity and hits light up the floor and the other fighter.
#[allow(clippy::type_complexity)]
fn lights(
    m: Res<Match>,
    fx: Res<Effects>,
    mut q: Query<(&GlowOf, &mut PointLight, &mut Transform), Without<FlashLight>>,
    mut flash: Single<(&mut PointLight, &mut Transform), With<FlashLight>>,
) {
    for (g, mut l, mut t) in &mut q {
        let f = &m.fight.fighters[g.0];
        let flicker = 0.65 + 0.35 * Rand::new(fx.tick / 2, g.0 as u32).f();
        let power = match f.action {
            _ if !f.uses_energy() => 0.0,
            Action::Fly => 150_000.0,
            Action::Attack {
                m: Move::Rush | Move::Rise | Move::Discharge,
                ..
            } => 420_000.0,
            Action::Attack { m, .. } if m.sky() => 300_000.0,
            Action::Attack { m: Move::Bolt, .. } => 160_000.0,
            Action::Attack { .. } if sparking(f) => 130_000.0,
            _ if f.energy > 85.0 => 90_000.0,
            _ => 0.0,
        };
        l.intensity += (power * flicker - l.intensity) * 0.4;
        t.translation = f.centre() + Vec3::new(f.facing.x, 0.2, f.facing.y) * 0.55;
    }
    let (l, t) = &mut *flash;
    let (at, c, power) = fx.flash;
    let peak = c.red.max(c.green).max(c.blue).max(0.01);
    l.color = LinearRgba::rgb(c.red / peak, c.green / peak, c.blue / peak).into();
    l.intensity = 900_000.0 * power;
    t.translation = at + Vec3::Y * 0.5;
}
