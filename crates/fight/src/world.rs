//! The match: two fighters, their projectiles, and everything that happens between them.

use crate::data::*;
use crate::fighter::{Action, Cue, Fighter, GRAB_REST, START_ENERGY, flat};
use crate::pose::Manner;
use crate::shape::Solid;
use crate::stage::Arena;
use crate::{Input, ball, button as b, stage};
use glam::{Vec2, Vec3};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Projectile {
    pub owner: usize,
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: u16,
    /// Runs along the floor, until there is none.
    pub wave: bool,
}

impl Projectile {
    /// Its front and its back.
    pub fn ends(&self) -> [Vec3; 2] {
        [self.pos, self.pos - self.vel.normalize_or_zero() * BOLT_LENGTH]
    }

    pub fn radius(&self) -> f32 {
        if self.wave { WAVE_RADIUS } else { BOLT_RADIUS }
    }
}

pub const BOLT_RADIUS: f32 = 0.22;
pub const BOLT_LENGTH: f32 = 0.4;
pub const WAVE_RADIUS: f32 = 0.42;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Event {
    Fighter {
        who: usize,
        cue: Cue,
    },
    Hit {
        by: usize,
        who: usize,
        at: Vec3,
        damage: f32,
        knock: f32,
        /// Which way it launches.
        away: Vec3,
        /// Frames both fighters freeze for.
        lag: u16,
        electric: bool,
        /// How many hits in a row this makes without a chance to act.
        strung: u8,
    },
    Block {
        who: usize,
        at: Vec3,
        perfect: bool,
    },
    ShieldBreak {
        who: usize,
    },
    Grab {
        by: usize,
        who: usize,
    },
    Ko {
        who: usize,
        at: Vec3,
    },
    Fizzle {
        at: Vec3,
    },
    Over {
        winner: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct World {
    pub time: u32,
    pub fighters: [Fighter; 2],
    pub bolts: Vec<Projectile>,
    pub winner: Option<usize>,
    /// The line the fight is on, from left to right in the picture. It comes round with the two of them,
    /// and stays as it is when one passes the other, so left stays left.
    pub line: Vec2,
    /// What happened on the last frame. Not part of the state that matters.
    pub events: Vec<Event>,
}

/// Into the picture, for a line that runs from left to right in it.
pub fn up(line: Vec2) -> Vec2 {
    Vec2::new(line.y, -line.x)
}

/// The first place a capsule touches a fighter on its way from the last frame to this one.
fn touches(was: [Vec3; 2], now: [Vec3; 2], radius: f32, f: &Fighter) -> Option<Vec3> {
    f.body
        .hurtboxes(f.kind, f.pos)
        .filter_map(|h| h.swept(was, now, radius))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// The same for a blow, which meets a shield first, and whether it did. What it catches outside the shield it hits.
fn meets(was: [Vec3; 2], now: [Vec3; 2], radius: f32, f: &Fighter) -> Option<(Vec3, bool)> {
    let shield = f.bubble().and_then(|(at, r)| Solid::round(at, at, r).swept(was, now, radius));
    match shield {
        Some((_, p)) => Some((p, true)),
        None => touches(was, now, radius, f).map(|p| (p, false)),
    }
}

/// One hit about to be dealt.
#[derive(Clone, Copy)]
struct Blow {
    damage: f32,
    angle: f32,
    base: f32,
    growth: f32,
    electric: bool,
    stun: u16,
    freeze: u16,
    /// Which move it belongs to, and whether that move has hit already.
    id: u8,
    again: bool,
    touch: Touch,
    /// It met a shield.
    blocked: bool,
}

/// How a blow reaches its target, which decides what a parry is worth and how long a shield is held.
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Body(Move),
    /// Something that goes off around whoever did it.
    Burst,
    Bolt,
}

impl Touch {
    /// Frames a shield is stuck, as in Ultimate: smashes and moves from the air hold it less.
    fn stun(self, damage: f32) -> u16 {
        use Move::*;
        let k = match self {
            Self::Bolt => 0.29,
            Self::Body(ForwardSmash | UpSmash | DownSmash) => 0.725,
            Self::Body(Nair | Fair | Bair | Uair | Dair | SkySpin | SkyLance | SkyArc | SkyDrop) => 0.33,
            _ => 1.0,
        };
        ((0.8 * damage * k + 2.0) as u16).min(60)
    }

    /// Frames of freeze a parry adds, for whoever swung and for whoever caught it.
    fn parried(self) -> [i16; 2] {
        match self {
            Self::Body(_) => [14, 11],
            Self::Burst => [14, 2],
            Self::Bolt => [0, -1],
        }
    }
}

/// A shield loses this much more than the hit would have hurt.
const SHIELD_WEAR: f32 = 1.19;

/// How hard a move of many hits pulls its target back to where it caught it, each frame. Between two
/// hits it undoes a held stick, or one push. Two pushes, made as the hit lands, are out: see
/// `Fighter::influence`.
const PULL: f32 = 0.11;

/// A hitbox that is out, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Live {
    pub hit: Hit,
    pub was: [Vec3; 2],
    pub now: [Vec3; 2],
}

/// Both fighters freeze when a hit lands, longer the harder it is and half as long again when it
/// is electric, as in Melee.
fn hitlag(damage: f32, electric: bool) -> u16 {
    ((damage / 3.0 + 3.0) * if electric { 1.5 } else { 1.0 }).min(20.0) as u16
}

/// In the yard there is nowhere to fall, so enough damage ends it, once the last hit has played out.
fn broken(f: &Fighter) -> bool {
    f.arena.walled && f.percent >= f.stats().breaks_at && f.hitlag == 0 && !matches!(f.action, Action::Hurt { .. } | Action::Held)
}

/// A hit about to be dealt, and what its owner was doing.
struct Landed {
    blocked: bool,
    hit: Hit,
    at: Vec3,
    behind: bool,
    m: Move,
    charge: u16,
    again: bool,
    face: Vec2,
}

/// Less than this to one side of straight is straight.
const ASTRAY: f32 = 0.3;
/// How far down the stick crouches and drops.
const LOW: f32 = 0.7;

impl World {
    pub fn new(kinds: [Kind; 2]) -> Self {
        Self::at(Arena::floating(), kinds)
    }

    pub fn at(arena: Arena, kinds: [Kind; 2]) -> Self {
        let line = Vec2::NEG_Y;
        let arena = arena.along(line);
        let mut w = Self {
            time: 0,
            fighters: [
                Fighter::new(kinds[0], Vec3::new(0.0, 0.0, stage::START), Vec2::new(0.0, -1.0)),
                Fighter::new(kinds[1], Vec3::new(0.0, 0.0, -stage::START), Vec2::new(0.0, 1.0)),
            ],
            bolts: vec![],
            winner: None,
            line,
            events: vec![],
        };
        for f in &mut w.fighters {
            f.arena = arena.clone();
            if arena.walled {
                f.stocks = 1;
            }
            if f.kind == Kind::Flyer {
                f.pos.y = 2.0;
                f.prev = f.pos;
                f.grounded = false;
                f.action = Action::Fly;
            }
        }
        w
    }

    /// Begin where the first one walked in, with the other across the ring. `forward` is the way the camera
    /// looked until now: of the two sides to see the fight from, take the one it has less far to turn to.
    pub fn meet(&mut self, at: Vec2, forward: Vec2) {
        let room = self.fighters[0].arena.radius - 0.8;
        let from = at.normalize_or(Vec2::Y);
        let spots = [from * at.length().clamp(1.5, room), -from * stage::START.min(room)];
        for (f, p) in self.fighters.iter_mut().zip(spots) {
            f.pos = Vec3::new(p.x, f.pos.y, p.y);
            f.prev = f.pos;
            f.facing = -p.normalize();
        }
        self.line = if up(-from).dot(forward) < 0.0 { from } else { -from };
    }

    pub fn step(&mut self, inputs: [Input; 2]) {
        self.events.clear();
        self.time += 1;
        for i in 0..2 {
            let (ahead, gap) = self.ahead(i);
            let (input, up) = self.steer(inputs[i]);
            let f = &mut self.fighters[i];
            (f.ahead, f.gap, f.right) = (ahead, gap, self.line);
            f.lean(up);
            f.read(input);
        }
        // Neither may see where the other has got to in this tick, or one side would be ahead.
        let targets = [1, 0].map(|i: usize| {
            let o = &self.fighters[i];
            (o.alive() && o.action != Action::Out).then_some(o.pos)
        });
        let pulls = [0, 1].map(|i| self.pull(i));
        let winds = [0, 1].map(|i| self.wind(i));
        for (i, target) in targets.into_iter().enumerate() {
            let f = &mut self.fighters[i];
            f.wind = winds[i];
            f.there = (f.there.1, 1.0);
            if let Some(vel) = pulls[i] {
                f.vel = vel;
            }
            if f.hitlag > 0 {
                f.hitlag -= 1;
                f.prev = f.pos;
                f.wriggle();
                if f.hitlag == 0 {
                    f.influence();
                }
            } else {
                f.step(target);
            }
        }
        self.holds();
        self.push_apart();
        self.straighten();
        for f in &mut self.fighters {
            f.pose(Manner::Ready);
        }
        self.attacks();
        self.grabs();
        self.swallows();
        self.cues();
        self.move_bolts();
        self.knockouts();
    }

    /// The way from `i` to the other, and how far that is. Right on top of each other it is to the right.
    fn ahead(&self, i: usize) -> (Vec2, f32) {
        let d = flat(self.fighters[1 - i].pos - self.fighters[i].pos).dot(self.line);
        (if d < 0.0 { -self.line } else { self.line }, d.abs())
    }

    /// The right stick pushed to the side that `way` is on.
    pub fn side(&self, way: Vec2) -> Vec2 {
        if way.dot(self.line) < 0.0 { Vec2::NEG_X } else { Vec2::X }
    }

    /// A fight is flat: left and right go along the line, and up and down are up and down. Returns the stick
    /// as what is left of it on the line, with the button for down, and how far up it is pushed.
    fn steer(&self, input: Input) -> (Input, f32) {
        let s = input.stick();
        let way = Vec2::new(s.dot(self.line), s.dot(up(self.line)));
        // All the way into a corner is all the way both ways, on a stick as on keys.
        let way = way * (s.length() / way.abs().max_element().max(1e-4)).min(2.0);
        let way = Vec2::select(way.abs().cmpgt(Vec2::splat(ASTRAY)), way, Vec2::ZERO);
        let down = if way.y < -LOW { b::DOWN } else { 0 };
        let along = Input::new(self.line * way.x, Vec2::ZERO, 0).stick;
        let input = Input {
            stick: along,
            buttons: input.buttons | down,
            ..input
        };
        (input, way.y.clamp(-1.0, 1.0))
    }

    /// Nobody leaves the line, whatever pushed them.
    fn straighten(&mut self) {
        let (line, off) = (self.line, up(self.line));
        let onto = |v: &mut Vec3| {
            let k = flat(*v).dot(off);
            (v.x, v.z) = (v.x - off.x * k, v.z - off.y * k);
        };
        for f in &mut self.fighters {
            [&mut f.pos, &mut f.vel, &mut f.knock].into_iter().for_each(onto);
            let k = f.facing.dot(line);
            f.facing = if k < 0.0 { -line } else { line };
        }
        for p in &mut self.bolts {
            onto(&mut p.vel);
        }
    }

    /// How `i` is carried along if it is caught in the middle of a move.
    fn pull(&mut self, i: usize) -> Option<Vec3> {
        let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
        if f.dragged == 0 || f.hitlag > 0 {
            return None;
        }
        if !matches!(o.action, Action::Attack { .. }) {
            self.fighters[i].dragged = 0;
            return None;
        }
        Some(o.vel + (o.pos + f.drag - f.pos) * PULL)
    }

    /// How the other's wormhole moves `i`.
    fn wind(&self, i: usize) -> Vec3 {
        let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
        let Some(mouth) = ball::mouth(o) else { return Vec3::ZERO };
        let loose = !f.intangible()
            && f.alive()
            && !matches!(
                f.action,
                Action::Held | Action::Holding { .. } | Action::Throwing { .. } | Action::Ledge | Action::Climb { .. }
            );
        // Only what is in front of it.
        let before = flat(f.pos - o.pos).dot(o.facing) > 0.0;
        if loose && before { ball::draft(mouth, f) } else { Vec3::ZERO }
    }

    /// Whoever gets as far as the wormhole goes in, shield or not.
    fn swallows(&mut self) {
        let caught = [0, 1].map(|i| {
            let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
            let Some(mouth) = ball::mouth(f).filter(|_| f.hitlag == 0) else {
                return false;
            };
            !o.intangible()
                && o.alive()
                && o.grab_proof == 0
                && !matches!(o.action, Action::Held | Action::Holding { .. } | Action::Throwing { .. })
                // Two of them: neither goes into the other's.
                && ball::mouth(o).is_none()
                && (o.centre() - mouth).length() < ball::SWALLOWS
        });
        let Some(i) = [0, 1].into_iter().find(|i| caught[*i]) else {
            return;
        };
        self.hold(1 - i);
        self.fighters[1 - i].grounded = false;
        let f = &mut self.fighters[i];
        f.set(Action::Throwing { t: Throw::WarpAhead });
        f.fast_fall = false;
        f.vel.y = f.vel.y.max(0.0);
        f.events.push(Cue::Warp);
    }

    /// `i` is caught, whatever it was doing.
    fn hold(&mut self, i: usize) {
        let o = &mut self.fighters[i];
        if matches!(o.action, Action::Blackout { .. }) {
            // Cut short, so it must not start over when they are let go.
            o.energy = START_ENERGY;
        }
        o.set(Action::Held);
        o.hitlag = 0;
        o.dragged = 0;
        o.mash = 0;
    }

    /// The way through the wormhole, for `j`: smaller and smaller into it, gone, and out of where it opens next.
    fn warp(&mut self, i: usize, j: usize) {
        let f = &mut self.fighters[i];
        if f.frame == WARP.1 {
            let (s, c) = (f.input.stick(), f.input.cstick());
            let t = if f.up > crate::fighter::UP || c.y > 0.6 || f.input.held(b::JUMP) {
                Throw::WarpUp
            } else if s.dot(f.facing) < -0.4 {
                Throw::WarpBack
            } else {
                Throw::WarpAhead
            };
            f.action = Action::Throwing { t };
        }
        let Action::Throwing { t } = f.action else { return };
        let frame = f.frame as f32;
        let (gone, opens) = (WARP.0 as f32, WARP.2 as f32);
        let at = if f.frame < WARP.1 {
            f.local(Vec3::new(0.0, 0.85, 1.0), f.pos)
        } else {
            f.exit(t)
        };
        let there = if f.frame < WARP.1 {
            1.0 - frame / gone
        } else {
            (frame - opens) / (t.release() as f32 - opens)
        };
        let face = -f.facing;
        let o = &mut self.fighters[j];
        o.there.1 = there.clamp(0.0, 1.0);
        let to = at - Vec3::Y * (o.centre().y - o.pos.y);
        // Drawn the last bit of the way, not put there.
        o.pos = if frame < gone { o.pos.lerp(to, 0.45) } else { to };
        o.prev = if frame < gone { o.prev } else { o.pos };
        o.facing = face;
    }

    /// Fighters are solid to each other on the ground.
    fn push_apart(&mut self) {
        let [a, c] = &mut self.fighters;
        let solid = |f: &Fighter| {
            !matches!(
                f.action,
                Action::Roll { .. }
                    | Action::Tech { .. }
                    | Action::Held
                    | Action::Holding { .. }
                    | Action::Throwing { .. }
                    | Action::Out
                    | Action::Respawn
                    | Action::Ledge
                    | Action::Climb { .. }
            ) && f.hitlag == 0
        };
        if !solid(a) || !solid(c) || !a.grounded || !c.grounded || (a.pos.y - c.pos.y).abs() > 1.0 {
            return;
        }
        let d = flat(c.pos - a.pos);
        let gap = a.stats().radius + c.stats().radius - d.length();
        if gap > 0.0 {
            let dir = d.normalize_or(a.facing) * (gap * 0.5).min(0.08);
            for (f, s) in [(a, -1.0), (c, 1.0)] {
                let p = f.pos + Vec3::new(dir.x, 0.0, dir.y) * s;
                if f.arena.supported(p) {
                    f.pos = p;
                }
            }
        }
    }

    /// The hitboxes a fighter has out.
    pub fn live_hits(f: &Fighter) -> impl Iterator<Item = Live> + '_ {
        f.move_data().into_iter().flat_map(move |(_, d)| {
            d.hits
                .iter()
                .filter(move |h| h.live(f.frame) && f.hit_groups & (1 << h.group) == 0)
                .map(move |h| {
                    let now = f.body.reach(h.a, h.b, h.reach, f.pos, false);
                    // A hitbox that has only just come out was nowhere before.
                    let was = if h.live(f.frame - 1) {
                        f.body.reach(h.a, h.b, h.reach, f.prev, true)
                    } else {
                        now
                    };
                    Live { hit: *h, was, now }
                })
        })
    }

    fn attacks(&mut self) {
        // Work out both sides before applying either, so trades are fair.
        let mut landed: [Option<Landed>; 2] = [None, None];
        for (i, landed) in landed.iter_mut().enumerate() {
            let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
            if f.hitlag > 0 || o.intangible() || !o.alive() {
                continue;
            }
            *landed = Self::live_hits(f).find_map(|l| {
                let (at, blocked) = meets(l.was, l.now, l.hit.radius, o)?;
                let behind = flat(l.now[1] - f.pos).dot(f.facing) < -0.2;
                Some(Landed {
                    hit: l.hit,
                    at,
                    blocked,
                    behind,
                    m: f.move_data()?.0,
                    charge: f.charge,
                    again: f.hit_groups != 0,
                    face: f.facing,
                })
            });
        }
        for (i, landed) in landed.into_iter().enumerate() {
            // Both can land at once. Then both are hit, though the first has already knocked the second
            // out of its move, so what matters about that was noted above.
            let Some(Landed {
                hit: h,
                at: point,
                blocked,
                behind,
                m,
                charge,
                again,
                face,
            }) = landed
            else {
                continue;
            };
            self.fighters[i].hit_groups |= 1 << h.group;
            let boost = 1.0 + charge as f32 / 60.0 * 0.37;
            let mut away = flat(self.fighters[1 - i].pos - self.fighters[i].pos).normalize_or(face);
            // Mostly the way the attacker faces, bent a little by where the target stands.
            let along = if behind { -face } else { face };
            away = (along * 0.65 + away * 0.35).normalize_or(along);
            // The rise takes its target along, whichever way it is steered.
            let steer = self.fighters[i].input.stick() * crate::fighter::RISE_STEER;
            let rising = m == Move::Rise && h.growth == 0.0;
            let (angle, away) = if rising && steer.length() > 0.1 {
                (libm::atan2f(1.0, steer.length()).to_degrees(), steer.normalize())
            } else if h.angle > 90.0 && behind {
                (180.0 - h.angle, away)
            } else {
                (h.angle, away)
            };
            let blow = Blow {
                damage: h.damage * boost,
                angle,
                base: h.base,
                growth: h.growth,
                electric: h.electric,
                stun: h.stun,
                freeze: h.freeze,
                id: m.id(),
                again,
                touch: Touch::Body(m),
                blocked,
            };
            let clean = !blocked;
            self.strike(i, 1 - i, blow, away, point);
            if h.drag > 0 && clean {
                let [f, o] = [&self.fighters[i], &self.fighters[1 - i]];
                let caught = o.pos - f.pos;
                let o = &mut self.fighters[1 - i];
                o.drag = caught.clamp_length_max(0.75);
                o.dragged = h.drag;
                o.knock = Vec3::ZERO;
                o.grounded = false;
                o.action = Action::Hurt {
                    frames: h.drag + 2,
                    tumble: false,
                };
            }
        }
    }

    fn strike(&mut self, by: usize, who: usize, blow: Blow, away: Vec2, at: Vec3) {
        let Blow {
            angle,
            base,
            growth,
            electric,
            id,
            ..
        } = blow;
        let f = &mut self.fighters[by];
        // The hits of one move wear it out together.
        if !blow.again {
            f.fresh = f.freshness(id);
            f.wear(id);
        }
        let damage = blow.damage * f.fresh;
        let lag = hitlag(damage, electric);
        let o = &mut self.fighters[who];
        if blow.blocked && o.parries() {
            let more = blow.touch.parried().map(|n| lag.saturating_add_signed(n));
            o.parry();
            o.hitlag = more[1].max(1);
            let f = &mut self.fighters[by];
            f.hitlag = f.hitlag.max(more[0]);
            self.events.push(Event::Block { who, at, perfect: true });
            return;
        }
        if blow.blocked && o.shielding() {
            {
                o.shield -= damage * SHIELD_WEAR;
                o.set(Action::ShieldStun {
                    frames: blow.touch.stun(damage),
                });
                let push = away * (damage * 0.055 + 0.25) * U;
                o.vel = Vec3::new(push.x, 0.0, push.y);
            }
            o.hitlag = lag;
            let broke = o.shield <= 0.0;
            if broke {
                o.break_shield();
            }
            let f = &mut self.fighters[by];
            f.hitlag = f.hitlag.max(lag);
            f.add_energy(if electric { 0.0 } else { damage * 0.3 });
            self.events.push(Event::Block { who, at, perfect: false });
            if broke {
                self.events.push(Event::ShieldBreak { who });
            }
            return;
        }
        let lag = lag + blow.freeze;
        // Whoever was in a hold comes out of it.
        let was = o.action;
        o.hurt(damage, angle, base, growth, away);
        if let Action::Hurt { frames, .. } = &mut o.action {
            *frames += blow.stun;
        }
        if was == Action::Held {
            o.grab_proof = GRAB_REST;
        }
        let strung = o.strung;
        // Being hit wears him down but never knocks him out: only his own specials do.
        o.add_energy(-(damage * 0.35).min((o.energy - 1.0).max(0.0)));
        o.hitlag = lag;
        let knock = o.knock.length() / (0.03 * U);
        let launch = o.knock.normalize_or_zero();
        let f = &mut self.fighters[by];
        if matches!(was, Action::Holding { .. } | Action::Throwing { .. }) && f.action == Action::Held {
            f.set(Action::Idle);
        }
        f.hitlag = f.hitlag.max(lag);
        // Fists and feet take energy. Electricity only spends it.
        f.add_energy(if electric { 0.0 } else { damage * 1.3 });
        f.damage_dealt += damage;
        self.events.push(Event::Hit {
            by,
            who,
            at,
            damage,
            knock,
            away: launch,
            lag,
            electric,
            strung,
        });
    }

    fn grab(f: &Fighter, before: bool) -> [Vec3; 2] {
        let pos = if before { f.prev } else { f.pos };
        f.body.reach(GRAB[0], GRAB[1], GRAB_REACH, pos, before)
    }

    /// The two ends of a grab that is out.
    pub fn live_grab(f: &Fighter) -> Option<[Vec3; 2]> {
        let live = f.action == Action::Grab && (GRAB_LIVE.0..=GRAB_LIVE.1).contains(&f.frame) && f.hitlag == 0;
        live.then(|| Self::grab(f, false))
    }

    fn grabs(&mut self) {
        let caught = [0, 1].map(|i| {
            let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
            let Some(now) = Self::live_grab(f) else { return false };
            let was = if f.frame > GRAB_LIVE.0 { Self::grab(f, true) } else { now };
            // Reeling from a hit, or in the air within reach: both can be caught, as in Melee.
            let free = !o.intangible()
                && o.alive()
                && o.grab_proof == 0
                // From the air only somebody else in the air: a shield has nothing to fear from above.
                && (f.grounded || !o.grounded)
                && !matches!(
                    o.action,
                    Action::Held | Action::Down | Action::Holding { .. } | Action::Throwing { .. }
                );
            free && touches(was, now, GRAB_RADIUS, o).is_some()
        });
        // Two at once: their hands meet, and neither has hold of the other.
        let Some(i) = [0, 1].into_iter().find(|i| caught[*i] && !caught[1 - *i]) else {
            return;
        };
        let high = (!self.fighters[i].grounded).then_some(HANG);
        self.hold(1 - i);
        let o = &mut self.fighters[1 - i];
        o.grounded = high.is_none();
        let frames = high.unwrap_or(80 + (o.percent * 0.9) as u16);
        let f = &mut self.fighters[i];
        f.set(Action::Holding {
            frames,
            pummel: 0,
            pummels: 0,
        });
        f.fast_fall = false;
        f.vel.y = f.vel.y.max(0.0);
        self.events.push(Event::Grab { by: i, who: 1 - i });
    }

    fn holds(&mut self) {
        for i in 0..2 {
            let j = 1 - i;
            match self.fighters[i].action {
                Action::Holding { frames, pummel, pummels } if self.fighters[j].action == Action::Held => {
                    self.place_held(i);
                    let f = &self.fighters[i];
                    if f.hitlag > 0 {
                        continue;
                    }
                    let (throw, way) = f.throw().unzip();
                    let hitting = pummels > 0 && f.frame < pummel + PUMMEL_TOTAL;
                    let free = f.frame + self.fighters[j].mash * 7 >= frames;
                    if !f.grounded {
                        // Nobody breaks out of this one: it is over too soon.
                        let t = match throw {
                            Some(Throw::Up) => Throw::AirUp,
                            Some(Throw::Forward | Throw::Back) => Throw::AirSide,
                            Some(_) => Throw::AirDown,
                            None if f.frame >= frames => Throw::AirDown,
                            None => continue,
                        };
                        if f.frame > 4 {
                            let f = &mut self.fighters[i];
                            if let (Throw::AirSide, Some(way)) = (t, way) {
                                f.facing = way;
                            }
                            f.set(Action::Throwing { t });
                        }
                    } else if hitting && (pummels == 1 || !free) {
                        // Nobody gets out of the first one.
                        if f.frame >= pummel + PUMMEL_HIT && f.hit_groups == 0 {
                            self.pummel(i, j);
                        }
                    } else if !hitting && f.frame > 4 && f.pummels() {
                        let f = &mut self.fighters[i];
                        f.eat(b::ATTACK);
                        f.eat(b::GRAB);
                        f.hit_groups = 0;
                        f.action = Action::Holding {
                            frames,
                            pummel: f.frame,
                            pummels: pummels.saturating_add(1),
                        };
                    } else if let Some(t) = throw.filter(|_| !hitting && f.frame > 4) {
                        self.fighters[i].set(Action::Throwing { t });
                    } else if free {
                        self.fighters[j].grab_proof = GRAB_REST;
                        for k in [i, j] {
                            self.fighters[k].set(Action::Land { lag: 14 });
                            let back = self.fighters[k].facing * -0.9 * U;
                            self.fighters[k].vel = Vec3::new(back.x, 0.0, back.y);
                        }
                    }
                }
                Action::Throwing { t } if self.fighters[j].action == Action::Held => {
                    if t.warps() {
                        self.warp(i, j);
                    } else {
                        self.place_held(i);
                    }
                    if self.fighters[i].frame >= t.release() {
                        let (damage, angle, base, growth) = t.hit();
                        let away = self.fighters[i].facing;
                        let at = self.fighters[j].centre();
                        self.fighters[j].grounded = false;
                        let blow = Blow {
                            damage,
                            angle,
                            base,
                            growth,
                            electric: t.warps(),
                            stun: 0,
                            freeze: 0,
                            id: t.id(),
                            again: false,
                            touch: Touch::Burst,
                            blocked: false,
                        };
                        self.strike(i, j, blow, away, at);
                    }
                }
                // The holder was knocked away.
                _ if self.fighters[j].action == Action::Held
                    && !matches!(self.fighters[i].action, Action::Holding { .. } | Action::Throwing { .. }) =>
                {
                    let o = &mut self.fighters[j];
                    o.set(if o.grounded { Action::Idle } else { Action::Air });
                }
                _ => {}
            }
        }
    }

    /// A blow to somebody held, who stays held.
    fn pummel(&mut self, by: usize, who: usize) {
        let o = &mut self.fighters[who];
        o.percent += PUMMEL_DAMAGE;
        o.hitlag = PUMMEL_LAG;
        o.strung = o.strung.saturating_add(1);
        o.strung_damage += PUMMEL_DAMAGE;
        let (at, strung) = (o.centre(), o.strung);
        let f = &mut self.fighters[by];
        f.hitlag = PUMMEL_LAG;
        f.hit_groups = 1;
        f.add_energy(PUMMEL_DAMAGE * 1.3);
        f.damage_dealt += PUMMEL_DAMAGE;
        self.events.push(Event::Hit {
            by,
            who,
            at,
            damage: PUMMEL_DAMAGE,
            knock: 0.0,
            away: Vec3::new(f.facing.x, 0.0, f.facing.y),
            lag: PUMMEL_LAG,
            electric: false,
            strung,
        });
    }

    fn place_held(&mut self, by: usize) {
        let f = &self.fighters[by];
        let p = f.local(Vec3::new(0.0, 0.0, 0.95), f.pos);
        let face = -f.facing;
        let o = &mut self.fighters[1 - by];
        o.pos = p;
        o.prev = p;
        o.facing = face;
    }

    fn cues(&mut self) {
        for i in 0..2 {
            for cue in std::mem::take(&mut self.fighters[i].events) {
                self.events.push(Event::Fighter { who: i, cue });
                match cue {
                    Cue::WornOut => self.events.push(Event::ShieldBreak { who: i }),
                    Cue::Fire => {
                        let f = &self.fighters[i];
                        let from = f.local(Vec3::new(0.0, 1.3, 0.8), f.pos);
                        let mut dir = Vec3::new(f.facing.x, 0.0, f.facing.y);
                        let o = &self.fighters[1 - i];
                        let to = o.centre() - from;
                        if o.alive() && flat(to).normalize_or_zero().dot(f.facing) > 0.85 {
                            dir = to.normalize_or(dir);
                        }
                        self.bolts.push(Projectile {
                            owner: i,
                            pos: from,
                            vel: dir * 3.0 * U,
                            life: 70,
                            wave: false,
                        });
                    }
                    Cue::Slam => {
                        let f = &self.fighters[i];
                        self.bolts.push(Projectile {
                            owner: i,
                            pos: f.local(Vec3::new(0.0, WAVE_RADIUS * 0.8, 0.6), f.pos),
                            vel: Vec3::new(f.facing.x, 0.0, f.facing.y) * 2.0 * U,
                            life: 20,
                            wave: true,
                        });
                    }
                    Cue::Discharge(spent) => {
                        let radius = 1.1 + spent * 0.03;
                        let (at, o) = (self.fighters[i].centre(), &self.fighters[1 - i]);
                        if let Some((_, blocked)) = (o.alive() && !o.intangible()).then(|| meets([at; 2], [at; 2], radius, o)).flatten() {
                            let away = flat(o.pos - at).normalize_or(self.fighters[i].facing);
                            let point = at.lerp(o.centre(), 0.6);
                            let blow = Blow {
                                damage: 5.0 + spent * 0.2,
                                angle: 48.0,
                                base: 40.0,
                                growth: 60.0 + spent * 0.4,
                                electric: true,
                                stun: 0,
                                freeze: 0,
                                id: Move::Discharge.id(),
                                again: false,
                                touch: Touch::Burst,
                                blocked,
                            };
                            self.strike(i, 1 - i, blow, away, point);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn move_bolts(&mut self) {
        let mut hits = vec![];
        for p in &mut self.bolts {
            let was = p.ends();
            p.pos += p.vel;
            p.life = p.life.saturating_sub(1);
            let o = &self.fighters[1 - p.owner];
            let struck = (o.alive() && !o.intangible()).then(|| meets(was, p.ends(), p.radius(), o));
            if let Some((at, blocked)) = struck.flatten() {
                p.life = 0;
                hits.push((p.owner, at, blocked, flat(p.vel).normalize_or(Vec2::X), p.wave));
            } else if p.wave && !o.arena.supported(p.pos - Vec3::Y * WAVE_RADIUS * 0.8) || p.pos.y < 0.0 && o.arena.over_main(p.pos) {
                p.life = 0;
            }
            if p.life == 0 {
                self.events.push(Event::Fizzle { at: p.pos });
            }
        }
        self.bolts.retain(|p| p.life > 0);
        for (by, at, blocked, away, wave) in hits {
            // The wave lifts them off their feet, a bolt pushes them away.
            let (damage, angle, base, growth) = if wave { (5.0, 68.0, 46.0, 42.0) } else { (6.0, 40.0, 14.0, 45.0) };
            let lag = self.fighters[by].hitlag;
            let blow = Blow {
                damage,
                angle,
                base,
                growth,
                electric: true,
                stun: 0,
                freeze: 0,
                id: if wave { Move::Rise } else { Move::Bolt }.id(),
                again: false,
                touch: Touch::Bolt,
                blocked,
            };
            self.strike(by, 1 - by, blow, away, at);
            self.fighters[by].hitlag = lag; // the shooter is far away, no freeze
        }
    }

    fn knockouts(&mut self) {
        let gone = |f: &Fighter| !matches!(f.action, Action::Out | Action::Respawn) && (f.arena.out_of_bounds(f.pos) || broken(f));
        let lost = [0, 1].map(|i| gone(&self.fighters[i]));
        // Both on their last, on the same frame: they go again.
        if lost == [true; 2] && self.fighters.iter().all(|f| f.stocks == 1) {
            self.fighters.iter_mut().for_each(|f| f.stocks += 1);
        }
        for (i, lost) in lost.into_iter().enumerate() {
            let f = &mut self.fighters[i];
            if !lost {
                continue;
            }
            let at = f.pos;
            f.stocks -= 1;
            f.percent = 0.0;
            f.refresh();
            f.energy = START_ENERGY;
            f.lift = 100.0;
            f.spent = false;
            f.shield = crate::fighter::SHIELD_MAX;
            f.vel = Vec3::ZERO;
            f.knock = Vec3::ZERO;
            f.hitlag = 0;
            f.grounded = false;
            f.air_jumps = f.stats().air_jumps;
            f.fast_fall = false;
            let side = self.line * if i == 0 { -2.5 } else { 2.5 };
            f.pos = Vec3::new(side.x, f.arena.entry(), side.y);
            f.prev = f.pos;
            f.facing = Vec2::new(0.0, if i == 0 { -1.0 } else { 1.0 });
            let out = f.stocks == 0;
            f.set(if out { Action::Out } else { Action::Respawn });
            self.events.push(Event::Ko { who: i, at });
            if out && self.winner.is_none() {
                self.winner = Some(1 - i);
                self.events.push(Event::Over { winner: 1 - i });
            }
        }
    }

    pub fn finite(&self) -> bool {
        self.fighters
            .iter()
            .all(|f| f.pos.is_finite() && f.vel.is_finite() && f.knock.is_finite() && f.facing.is_finite())
    }
}
