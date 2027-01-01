//! One fighter: movement, actions and the energy meter. Everything between two fighters
//! (hits, grabs, projectiles) is in `world.rs`.

use crate::ball;
use crate::body::Body;
use crate::data::*;
use crate::ecb::Ecb;
use crate::num::Trig;
use crate::pose::Manner;
use crate::stage::{Arena, Disc};
use crate::{Input, button as b};
use glam::{Quat, Vec2, Vec3};
use serde::Serialize;

pub const MAX_ENERGY: f32 = 100.0;
pub const START_ENERGY: f32 = 50.0;
/// Below this, energy comes back slowly on the ground.
const LOW_ENERGY: f32 = 22.0;
// Shields go by the numbers of Super Smash Bros. Ultimate.
pub const SHIELD_MAX: f32 = 50.0;
const SHIELD_DRAIN: f32 = 0.15;
const SHIELD_GROWTH: f32 = 0.08;
/// Frames a shield is up at least, and how long letting go of it takes.
const SHIELD_LEAST: u16 = 3;
pub const LOWERING: u16 = 11;
/// A hit in so many frames after letting go is parried.
const PARRY: u16 = 5;
/// A dash goes on for this many frames whatever the stick does, and turns back no sooner. Asked for
/// earlier, it does so then. So the shortest dash dance still goes somewhere.
const DASH_LEAST: u16 = 7;
/// And from here on it is a run, which has to brake to turn.
const DASH_MOST: u16 = 11;
pub const DANCE_ENERGY: f32 = 1.0;
/// How much of its speed a dash back has on its first frames: he plants a foot and pushes off.
const PUSH_OFF: [f32; 2] = [0.15, 0.6];
/// The same for one from standing, which is at full speed on its fourth frame.
const PICK_UP: [f32; 3] = [0.25, 0.55, 0.85];
/// After a block, the next letting go only parries if it comes this much later.
const PARRY_REST: u16 = 3;
/// And a grab out of the shield is this much later.
const BRACED: u16 = 4;
pub const STOCKS: u8 = 3;
const BLACKOUT_FRAMES: u16 = 150;
/// Shield this many frames before the floor or a wall, and you catch yourself.
const TECH_WINDOW: u16 = 20;
/// Presses this soon after one that counted do not: it has to be timed, not mashed.
const TECH_REST: u16 = 40;
/// A press on any of the last nine recovery frames counts on the first free frame.
const BUFFER: u16 = 9;
/// Turning a dash and starting a fast fall have their own shorter window.
const MOTION: u16 = 6;
/// How far one push of the stick moves someone frozen by a hit. This is smash DI.
pub const PUSH: f32 = 3.0 * U;
/// Pushes that count for each hit.
pub const PUSHES: f32 = 2.0;
/// Holding the stick as the freeze ends moves half as far as a push, on top of the pushes. This is ASDI.
const DRIFT: f32 = 0.5;
/// A push this many frames before the hit counts too: seeing it coming is what smash DI is about.
const FORESIGHT: u16 = 5;
/// Pushing this often within a moment is flailing, not reading, and is worth only this much.
const FLAILING: f32 = 2.4;
/// From here on the stick is a dash. Short of it, it walks.
pub const GO: f32 = 0.7;
const WAVE_DIAGONAL: f32 = 1.8 * U;
const WAVE_STRAIGHT: f32 = 2.4 * U;
/// How fast it goes down, so that a late one is soon on the floor too.
const WAVE_DOWN: f32 = 2.2 * U;
/// How far up the stick asks for what goes up.
pub const UP: f32 = 0.6;
/// Ultimate's normal stick sensitivity, counting the frame of the flick.
const HARD: f32 = 0.8;
const VERTICAL: u16 = 4;
const SIDE: u16 = 6;
/// A neutral press still lunges this early in a dash.
const DASH_HIT: u16 = DASH_LEAST - 1;
const FLAIL_WORTH: f32 = 0.2;
/// Frames a light hit leaves someone open for who was lying down.
const RESET: u16 = 22;
/// Speed on a frame of a roll that takes `long` frames and goes `far`: a push off at once, and
/// it runs out by itself.
fn glide(frame: u16, long: u16, far: f32) -> f32 {
    let t = (f32::from(frame) / f32::from(long)).min(1.0);
    12.0 * t * (1.0 - t) * (1.0 - t) * far / f32::from(long)
}

/// Time from leaving the dead zone or reversing, not from reaching the rim.
fn flick_age(age: u16, before: f32, now: f32) -> u16 {
    if now != 0.0 && now * before <= 0.0 {
        0
    } else {
        age.saturating_add(1)
    }
}

/// Frames a roll takes, and the one on which the turn is over.
const ROLL: u16 = 30;
const ROLL_OVER: u16 = 15;
/// How hard a fresh shield stops a run, in times the usual grip.
const BRAKE: f32 = 6.0;
/// Frames after a hold in which nobody can be grabbed again.
pub const GRAB_REST: u16 = 60;
/// How much of its damage a move loses for each of the last nine hits that was the same move, the
/// newest first, as in Melee.
const STALE: [f32; 9] = [0.09, 0.08, 0.07, 0.06, 0.05, 0.04, 0.03, 0.02, 0.01];
/// Energy at which the third drops out of flight.
const LEAST_FLIGHT: f32 = 4.0;
/// Frames the third stays level in flight after jump is let go.
const HOVER: u16 = 50;
/// How far the stick bends the third's rise: sideways for each metre up.
pub const RISE_STEER: f32 = 0.75;
/// Speed lost in the air each frame with the stick let go, or beyond top speed.
const AIR_FRICTION: f32 = 0.02 * U;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Action {
    Idle,
    /// Down held on the ground. Hits taken here launch a third less.
    Crouch,
    /// Only on foot, outside fights.
    Walk,
    Dash,
    Run,
    /// Turning around at a run, toward `to`.
    RunTurn {
        to: Vec2,
    },
    Skid,
    /// Letting go of the shield. A hit right at its start is parried.
    Lower,
    /// Caught a hit that way: frozen for a moment, and then free to do anything.
    Parry,
    JumpSquat {
        short: bool,
    },
    Air,
    Fly,
    AirDodge {
        dir: Vec3,
    },
    /// Falling after a recovery move, unable to act.
    Helpless,
    Land {
        lag: u16,
    },
    Attack {
        m: Move,
        air: bool,
    },
    Shield,
    ShieldStun {
        frames: u16,
    },
    /// Shield broken: open to anything.
    Dizzy,
    SpotDodge,
    Roll {
        dir: Vec2,
    },
    Grab,
    Holding {
        frames: u16,
        /// The frame on which the last blow to whoever is held began, and how many there were.
        pummel: u16,
        pummels: u8,
    },
    Held,
    Throwing {
        t: Throw,
    },
    Hurt {
        frames: u16,
        tumble: bool,
    },
    Down,
    GetUp {
        dir: Vec2,
    },
    /// Landed on hands and feet out of a launch, on the spot or rolling off to a side.
    Tech {
        dir: Vec2,
    },
    Ledge,
    Climb {
        from: Vec3,
        to: Vec3,
    },
    /// Energy ran out, or there was too much of it.
    Blackout {
        over: bool,
    },
    Respawn,
    Out,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Fighter {
    pub kind: Kind,
    pub arena: Arena,
    pub pos: Vec3,
    pub prev: Vec3,
    pub vel: Vec3,
    /// Its pose, its bones, and so the shape that can hit and be hit.
    pub body: Body,
    /// Knockback is kept apart from the fighter's own movement and decays by itself, as in Melee.
    pub knock: Vec3,
    /// Unit vector on the ground plane (x, z).
    pub facing: Vec2,
    pub action: Action,
    pub frame: u16,
    pub grounded: bool,
    pub percent: f32,
    /// The way to the opponent, and how far off they are. Set by the world on every frame.
    pub ahead: Vec2,
    pub gap: f32,
    /// How far up the stick is, -1 for down. Smash DI counts the hard push itself.
    pub up: f32,
    up_push: bool,
    up_flick: u16,
    side_flick: u16,
    /// Frames since the last blocked hit let go of him, and whether this shield can still parry.
    braced: u16,
    parries: bool,
    /// Frames since the stick was pushed against the dash he is in, and whether that began as a turn itself.
    against: u16,
    pub(crate) doubled: bool,
    /// Pick the move and its direction at the press, not when recovery ends.
    attack: Move,
    aim: Vec2,
    /// That press was the C-stick down, which is a spot dodge once the shield is up.
    c_low: bool,
    /// To the right along the line, as the camera has it. Set by the world on every frame.
    pub right: Vec2,
    /// Always at its start value for fighters without an energy meter.
    pub energy: f32,
    /// How rested the flyer's leaves are, up to 100.
    pub lift: f32,
    /// They gave out, and it is on foot until they are rested.
    pub spent: bool,
    /// Frames of hovering since jump was let go.
    hover: u16,
    pub shield: f32,
    pub stocks: u8,
    pub air_jumps: u8,
    pub hitlag: u16,
    pub invuln: u16,
    pub fast_fall: bool,
    /// Rushed since it last stood on the ground: once is all it gets.
    pub rushed: bool,
    /// Turning over in a second jump: 1 forward, -1 backward, 0 not at all.
    pub flip: i8,
    /// The way he jumped off the ground, seen from the way he faces: 1 ahead, -1 back, 0 straight up.
    pub hop: i8,
    pub charge: u16,
    /// Which hit groups of the current move already connected.
    pub hit_groups: u8,
    bounced: bool,
    /// Total damage dealt this match, for scoring and training rewards.
    pub damage_dealt: f32,
    pub input: Input,
    pub last: Input,
    since: [u16; 6],
    jump_held: u16,
    air_time: u16,
    drop_through: u16,
    ledge_cooldown: u16,
    /// What it is hanging from, or last hung from.
    pub perch: Disc,
    /// What it meets the stage with.
    pub ecb: Ecb,
    pub mash: u16,
    /// The way to throw that was asked for last, by the C stick, jump or down, until there is time for it.
    toss: Vec2,
    /// Frames since the shield press that may still catch a fall.
    tech: u16,
    /// What its last hits were, the newest first.
    recent: [u8; 9],
    /// How fresh the move it is hitting with was.
    pub fresh: f32,
    /// Frames in which it cannot be grabbed.
    pub grab_proof: u16,
    /// Frames since the stick was last pushed, and how much of that there was lately.
    pushed: u16,
    flail: f32,
    /// How many pushes have counted since the last hit.
    pub nudged: f32,
    /// A push made just before the hit, waiting for the freeze.
    foreseen: Vec3,
    /// Held by a move of many hits: frames left, and where, from the feet of whoever does it.
    pub dragged: u16,
    pub drag: Vec3,
    /// How a wormhole moves it on this frame. Set by the world.
    pub wind: Vec3,
    /// How much of it is there, on the last frame and on this: less while it goes through one.
    pub there: (f32, f32),
    /// Hits taken in a row without a chance to act, and the damage they did.
    pub strung: u8,
    pub strung_damage: f32,
    pub events: Vec<Cue>,
}

/// Things worth a sound or an effect that involve one fighter.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Cue {
    Jump,
    AirJump,
    Land,
    Dash,
    /// Stopped short by a shield.
    Brake,
    FastFall,
    FlyStart,
    Dodge,
    Swing(Move),
    Fire,
    Discharge(f32),
    Tech,
    Blackout {
        over: bool,
    },
    /// The flyer's leaves gave out, or are ready again.
    Spent,
    Rested,
    /// Out of the hold of a move of many hits.
    Slip,
    /// A shield held up until it broke by itself.
    WornOut,
    /// Too far away for the remote, or no energy left for another jump.
    NoSignal,
    /// Swallowed somebody.
    Warp,
    /// Came down so hard that a wave runs off along the floor.
    Slam,
}

fn bit(i: usize) -> u8 {
    1 << i
}

fn approach(v: f32, target: f32, step: f32) -> f32 {
    if v < target {
        (v + step).min(target)
    } else {
        (v - step).max(target)
    }
}

fn approach2(v: Vec2, target: Vec2, step: f32) -> Vec2 {
    let d = target - v;
    if d.length() <= step { target } else { v + d.normalize() * step }
}

impl Fighter {
    pub fn new(kind: Kind, pos: Vec3, facing: Vec2) -> Self {
        Self {
            kind,
            arena: Arena::floating(),
            pos,
            prev: pos,
            body: Body::new(kind, facing),
            vel: Vec3::ZERO,
            knock: Vec3::ZERO,
            facing,
            action: Action::Idle,
            frame: 0,
            grounded: true,
            percent: 0.0,
            ahead: facing,
            gap: 0.0,
            right: facing,
            energy: START_ENERGY,
            lift: 100.0,
            spent: false,
            hover: 0,
            shield: SHIELD_MAX,
            stocks: STOCKS,
            air_jumps: kind.stats().air_jumps,
            hitlag: 0,
            invuln: 0,
            fast_fall: false,
            rushed: false,
            flip: 0,
            hop: 0,
            up: 0.0,
            up_push: false,
            up_flick: 999,
            side_flick: 999,
            braced: 999,
            parries: false,
            against: 999,
            doubled: false,
            attack: Move::Jab1,
            aim: Vec2::ZERO,
            c_low: false,
            charge: 0,
            hit_groups: 0,
            bounced: false,
            damage_dealt: 0.0,
            input: Input::default(),
            last: Input::default(),
            since: [999; 6],
            jump_held: 0,
            air_time: 0,
            drop_through: 0,
            ledge_cooldown: 0,
            perch: Arena::floating().floor_disc(),
            ecb: Ecb::standing(kind),
            mash: 0,
            tech: 999,
            toss: Vec2::ZERO,
            recent: [0; 9],
            fresh: 1.0,
            grab_proof: 0,
            pushed: 999,
            flail: 0.0,
            nudged: 0.0,
            foreseen: Vec3::ZERO,
            wind: Vec3::ZERO,
            there: (1.0, 1.0),
            dragged: 0,
            drag: Vec3::ZERO,
            strung: 0,
            strung_damage: 0.0,
            events: vec![],
        }
    }

    pub fn stats(&self) -> &'static Stats {
        self.kind.stats()
    }

    pub fn uses_energy(&self) -> bool {
        matches!(self.kind, Kind::Third | Kind::Ball)
    }

    /// The flyer, with leaves that still carry it.
    pub fn aloft(&self) -> bool {
        self.kind == Kind::Flyer && !self.spent
    }

    /// Time in the air wears the leaves out, time on the ground rests them.
    fn tire(&mut self) {
        let Some(f) = self.stats().flight.filter(|f| f.time > 0) else {
            return;
        };
        if !self.spent {
            if matches!(self.action, Action::Fly | Action::Attack { .. }) {
                self.lift = (self.lift - 100.0 / f.time as f32).max(0.0);
            }
            // Never in the middle of a dive.
            if self.lift <= 0.0 && self.action == Action::Fly {
                self.spent = true;
                self.set(Action::Air);
                self.events.push(Cue::Spent);
            }
        } else if self.grounded && !matches!(self.action, Action::Hurt { .. } | Action::Down | Action::Dizzy) {
            self.lift += 100.0 / f.rest as f32;
            if self.lift >= 100.0 {
                self.lift = 100.0;
                self.spent = false;
                self.events.push(Cue::Rested);
            }
        }
    }

    pub fn set(&mut self, action: Action) {
        self.action = action;
        self.frame = 0;
        self.flip = 0;
        self.hop = 0;
    }

    pub fn right(&self) -> Vec2 {
        Vec2::new(-self.facing.y, self.facing.x)
    }

    /// A point given as (right, up, forward) from the feet.
    pub fn local(&self, at: Vec3, origin: Vec3) -> Vec3 {
        let (r, f) = (self.right(), self.facing);
        origin + Vec3::new(r.x * at.x + f.x * at.z, at.y, r.y * at.x + f.y * at.z)
    }

    /// Where the wormhole opens again to let somebody out.
    pub fn exit(&self, t: Throw) -> Vec3 {
        let at = match t {
            Throw::WarpUp => Vec3::new(0.0, 2.7, 0.0),
            Throw::WarpBack => Vec3::new(0.0, 1.1, -1.4),
            _ => Vec3::new(0.0, 1.1, 1.4),
        };
        self.local(at, self.pos)
    }

    /// Move the body on by a frame.
    pub fn pose(&mut self, manner: Manner) {
        let mut body = self.body.clone();
        body.tick(self, manner);
        self.body = body;
    }

    pub fn centre(&self) -> Vec3 {
        self.pos + Vec3::Y * self.stats().height * 0.55
    }

    pub fn move_data(&self) -> Option<(Move, MoveData)> {
        match self.action {
            Action::Attack { m, .. } => move_data(self.kind, m).map(|d| (m, d)),
            _ => None,
        }
    }

    pub fn intangible(&self) -> bool {
        self.invuln > 0
            || match self.action {
                Action::Parry => true,
                Action::SpotDodge => (2..=15).contains(&self.frame),
                // As long as he is tucked in.
                Action::Roll { .. } => (4..=16).contains(&self.frame),
                Action::AirDodge { .. } => (4..=29).contains(&self.frame),
                Action::GetUp { .. } => self.frame <= 22,
                Action::Tech { .. } => self.frame <= 20,
                Action::Climb { .. } => self.frame <= 24,
                Action::Respawn | Action::Out => true,
                _ => false,
            }
    }

    /// In no state to do anything about the next hit.
    pub fn helpless(&self) -> bool {
        match self.action {
            Action::Hurt { frames, .. } => self.frame < frames,
            Action::Held | Action::Dizzy | Action::Blackout { .. } => true,
            _ => false,
        }
    }

    /// What is left of a move's damage after using it over and over.
    pub fn freshness(&self, id: u8) -> f32 {
        let stale = self.recent.iter().zip(STALE).filter(|(m, _)| **m == id);
        1.0 - stale.map(|(_, s)| s).sum::<f32>()
    }

    /// Remember a hit with `id`, never 0.
    pub fn wear(&mut self, id: u8) {
        self.recent.rotate_right(1);
        self.recent[0] = id;
    }

    pub fn refresh(&mut self) {
        self.recent = [0; 9];
    }

    pub fn shielding(&self) -> bool {
        matches!(self.action, Action::Shield | Action::ShieldStun { .. })
    }

    /// The shield as it is now, its middle and its radius. As in Ultimate it covers all of a fighter while it is
    /// whole and shrinks with what is left of it, so that at last a head or a foot looks out. One that parries
    /// is always whole.
    pub fn bubble(&self) -> Option<(Vec3, f32)> {
        let left = match () {
            _ if self.parries() => 1.0,
            _ if self.shielding() => (self.shield / SHIELD_MAX).clamp(0.0, 1.0),
            _ => return None,
        };
        let (at, whole) = crate::data::shield(self.kind);
        Some((self.local(at, self.pos), whole * (0.15 + 0.85 * left)))
    }

    /// Letting go of a shield right as a hit lands.
    pub fn parries(&self) -> bool {
        self.action == Action::Lower && self.parries && self.frame < PARRY
    }

    /// Caught it: nothing lost, and whoever swung is stuck for longer than he is.
    pub fn parry(&mut self) {
        self.set(Action::Parry);
        self.vel = Vec3::ZERO;
    }

    /// The throw that is asked for, and for one to the side which way that is.
    pub fn throw(&self) -> Option<(Throw, Vec2)> {
        let (c, stick) = (self.toss, self.input.stick());
        let way = match c {
            Vec2::ZERO if self.up > UP => return Some((Throw::Up, self.facing)),
            Vec2::ZERO if stick.length() > 0.5 => stick.normalize(),
            Vec2::ZERO => return None,
            _ if c.x.abs() > c.y.abs() => self.right * c.x.signum(),
            _ => return Some((if c.y > 0.0 { Throw::Up } else { Throw::Down }, self.facing)),
        };
        Some((if way.dot(self.facing) < -0.4 { Throw::Back } else { Throw::Forward }, way))
    }

    /// Asked to hit whoever he holds, as early as the blow before, and not to throw since.
    pub fn pummels(&self) -> bool {
        let asked = |btn: u8| self.since[btn.trailing_zeros() as usize] < PUMMEL_TOTAL;
        self.toss == Vec2::ZERO && (asked(b::ATTACK) || asked(b::GRAB))
    }

    /// Let go of the shield.
    fn lower(&mut self) {
        self.parries = self.braced >= PARRY_REST;
        self.set(Action::Lower);
    }

    /// What needs no letting go first: a jump, an up smash, and the way up.
    fn out_of_shield(&mut self) -> bool {
        if self.buffered(b::ATTACK) && self.attack == Move::UpSmash {
            self.eat(b::ATTACK);
            self.start_attack(Move::UpSmash, false);
            true
        } else if self.attack == Move::Rise && self.special() {
            true
        } else if self.buffered(b::JUMP) {
            self.eat(b::JUMP);
            self.set(Action::JumpSquat { short: false });
            true
        } else {
            false
        }
    }

    pub fn alive(&self) -> bool {
        self.stocks > 0
    }

    fn pressed(&self, btn: u8) -> bool {
        let fresh = |b: u8| self.input.held(b) && !self.last.held(b);
        fresh(btn) || btn == b::SHIELD && fresh(b::RESHIELD)
    }

    /// Pressed within the last few frames, so a slightly early press still counts.
    fn buffered(&self, btn: u8) -> bool {
        self.since[btn.trailing_zeros() as usize] <= BUFFER
    }

    pub(crate) fn eat(&mut self, btn: u8) {
        self.since[btn.trailing_zeros() as usize] = 999;
    }

    pub fn add_energy(&mut self, amount: f32) {
        if self.uses_energy() && !matches!(self.action, Action::Blackout { .. }) {
            self.energy = (self.energy + amount).clamp(0.0, MAX_ENERGY);
        }
    }

    /// Whether a dash attack still comes out with the stick released.
    pub fn can_dash_attack(&self) -> bool {
        self.action == Action::Dash && self.frame < DASH_HIT
    }

    fn strike(&self, c: Vec2) -> (Move, Vec2) {
        use Move::*;
        let stick = self.input.stick();
        let light = self.input.held(b::TILT);
        if c != Vec2::ZERO {
            return if c.x.abs() > c.y.abs() {
                (if light { ForwardTilt } else { ForwardSmash }, self.right * c.x.signum())
            } else if c.y > 0.0 {
                (if light { UpTilt } else { UpSmash }, stick)
            } else {
                (if light { DownTilt } else { DownSmash }, stick)
            };
        }
        let side = stick.length();
        let hard = !light && self.up.abs() > HARD && self.up_flick < VERTICAL;
        let m = if self.up > UP.min(side) {
            if hard { UpSmash } else { UpTilt }
        } else if self.up < -UP.min(side) || self.input.held(b::DOWN) {
            if hard { DownSmash } else { DownTilt }
        } else if !light && matches!(self.action, Action::Dash | Action::Run) && stick.dot(self.facing) > GO {
            DashAttack
        } else if side > 0.3 {
            if !light && side > HARD && self.side_flick < SIDE {
                ForwardSmash
            } else {
                ForwardTilt
            }
        } else if self.can_dash_attack() {
            DashAttack
        } else {
            Jab1
        };
        (m, stick)
    }

    /// Move the timers that run even in hitlag, and remember the input.
    pub fn read(&mut self, input: Input) {
        self.last = self.input;
        self.input = input;
        let stick = input.stick();
        self.side_flick = flick_age(self.side_flick, self.last.stick().dot(self.right), stick.dot(self.right));
        for i in 0..6 {
            self.since[i] = match self.pressed(bit(i)) {
                true => 0,
                // Presses wait out the freeze of a hit, so what comes next can be asked for during it.
                false if self.hitlag > 0 => self.since[i],
                false => self.since[i].saturating_add(1),
            };
        }
        // A new attack replaces the old one, even when switching between special and normal.
        let c = input.cstick();
        let flicked = Input::c_active(c) && !Input::c_active(self.last.cstick());
        if self.pressed(b::SPECIAL) {
            self.eat(b::ATTACK);
            self.aim = stick;
            self.attack = if input.held(b::JUMP) || c.y > UP || self.up > UP {
                Move::Rise
            } else if input.held(b::DOWN) {
                Move::Discharge
            } else if stick.length() > 0.4 {
                Move::Rush
            } else {
                Move::Bolt
            };
        } else if self.pressed(b::ATTACK) || flicked {
            let (m, aim) = self.strike(if flicked { c } else { Vec2::ZERO });
            let low = flicked && c.y < 0.0 && c.y.abs() >= c.x.abs();
            // A C-stick tilt is not a shield grab.
            if self.pressed(b::ATTACK) || low || m == Move::UpSmash || !self.shielding() {
                self.eat(b::SPECIAL);
                self.since[b::ATTACK.trailing_zeros() as usize] = 0;
                (self.attack, self.aim, self.c_low) = (m, aim, low);
            }
        }
        // In a hold the last thing asked for counts, a throw or a blow.
        let holding = matches!(self.action, Action::Holding { .. });
        if flicked {
            self.toss = c;
        } else if !holding && self.action != Action::Grab || self.pressed(b::ATTACK) || self.pressed(b::GRAB) {
            self.toss = Vec2::ZERO;
        } else if holding && self.pressed(b::JUMP) {
            self.toss = Vec2::Y;
        } else if holding && self.pressed(b::DOWN) {
            self.toss = Vec2::NEG_Y;
        }
        if self.pressed(b::SHIELD) && self.tech > TECH_REST {
            self.tech = 0;
        } else if self.hitlag == 0 {
            self.tech = self.tech.saturating_add(1);
        }
        self.jump_held = if input.held(b::JUMP) { self.jump_held.saturating_add(1) } else { 0 };
        if self.input.buttons & !self.last.buttons & !b::TILT != 0 {
            self.mash += 1;
        }
        self.flail = (self.flail - 0.06).max(0.0);
        if self.pushes() {
            self.pushed = 0;
            self.flail = (self.flail + 1.0).min(FLAILING * 1.6);
        } else {
            self.pushed = self.pushed.saturating_add(1);
        }
    }

    pub fn step(&mut self, target: Option<Vec3>) {
        self.frame = self.frame.saturating_add(1);
        self.invuln = self.invuln.saturating_sub(1);
        self.drop_through = self.drop_through.saturating_sub(1);
        self.ledge_cooldown = self.ledge_cooldown.saturating_sub(1);
        self.grab_proof = self.grab_proof.saturating_sub(1);
        if self.grounded && self.move_data().is_none() || self.action == Action::Ledge {
            self.rushed = false;
        }
        self.dragged = self.dragged.saturating_sub(1);
        self.air_time = if self.grounded { 0 } else { self.air_time.saturating_add(1) };
        if !self.shielding() {
            self.shield = (self.shield + SHIELD_GROWTH).min(SHIELD_MAX);
        }
        self.braced = self.braced.saturating_add(1);
        if self.uses_energy()
            && !matches!(self.action, Action::Blackout { .. } | Action::Out | Action::Respawn | Action::Held)
            && (self.energy >= MAX_ENERGY || self.energy <= 0.0)
        {
            let over = self.energy >= MAX_ENERGY;
            self.set(Action::Blackout { over });
            self.events.push(Cue::Blackout { over });
        }
        // On his feet he never stays empty for long.
        if self.grounded && self.energy < LOW_ENERGY {
            self.add_energy(0.05);
        }
        self.tire();
        self.act(target);
        if !self.helpless() {
            self.strung = 0;
            self.strung_damage = 0.0;
        }
        self.physics();
    }

    /// How far up the stick is, before [`Self::read`].
    pub fn lean(&mut self, up: f32) {
        self.up_push = up.abs() > HARD && self.up * up.signum() <= HARD;
        self.up_flick = flick_age(self.up_flick, self.up, up);
        self.up = up;
    }

    /// Toward the right or the left of the picture, whichever `way` is nearer to.
    fn side(&self, way: Vec2) -> Vec2 {
        if way.dot(self.right) < 0.0 { -self.right } else { self.right }
    }

    // --- decisions -----------------------------------------------------------

    fn act(&mut self, target: Option<Vec3>) {
        let s = self.stats();
        let stick = self.input.stick();
        if self.aloft() {
            // It does not stand while it can fly: anything that would put it there takes off instead.
            let idle = matches!(
                self.action,
                Action::Idle
                    | Action::Walk
                    | Action::Dash
                    | Action::Run
                    | Action::RunTurn { .. }
                    | Action::Skid
                    | Action::Air
                    | Action::Land { .. }
                    | Action::Helpless
            );
            if idle {
                self.set(Action::Fly);
            }
            if self.action == Action::Fly && self.grounded {
                self.grounded = false;
                self.pos.y += 0.02;
                self.vel.y = s.flight.map_or(0.0, |f| f.rise);
            }
        }
        match self.action {
            Action::Idle | Action::Walk => {
                if self.ground_options(true) {
                    return;
                }
                if self.input.held(b::DOWN) {
                    return self.set(Action::Crouch);
                }
                // Enough of a push is a dash, however it got there. Less is a walk, and round first if need be.
                if stick.length() > GO {
                    self.start_dash(stick);
                } else if stick.length() > 0.0 {
                    self.turn_to(stick);
                    if self.action == Action::Idle {
                        self.set(Action::Walk);
                    }
                } else if self.action == Action::Walk {
                    self.set(Action::Idle);
                }
            }
            Action::Crouch => {
                if self.ground_options(true) {
                    return;
                }
                if !self.input.held(b::DOWN) {
                    self.set(Action::Idle);
                }
            }
            Action::Dash => {
                if self.ground_options(false) {
                    return;
                }
                // Dash dance: pushed the other way, he turns as soon as the dash has gone somewhere.
                self.against = self.against.saturating_add(1);
                if stick.length() > GO && stick.dot(self.facing) < 0.0 {
                    // An early turn still moves him, but only a timed push earns energy.
                    if self.grounded && (DASH_LEAST..=DASH_MOST).contains(&self.frame) && self.against >= MOTION {
                        self.add_energy((START_ENERGY - self.energy).clamp(0.0, DANCE_ENERGY));
                    }
                    self.against = 0;
                }
                if self.frame >= DASH_LEAST && self.against < MOTION {
                    self.start_dash(-self.facing);
                } else if self.frame >= DASH_MOST && stick.length() > 0.6 {
                    self.set(Action::Run);
                } else if self.frame >= 15 {
                    self.set(Action::Idle);
                }
            }
            Action::Run => {
                if self.ground_options(false) {
                    return;
                }
                if self.input.held(b::DOWN) {
                    self.set(Action::Crouch);
                } else if stick.length() < 0.5 {
                    self.set(Action::Skid);
                } else if stick.normalize().dot(self.facing) < -0.4 {
                    self.set(Action::RunTurn { to: stick.normalize() });
                }
            }
            Action::RunTurn { to } => {
                // Plant, slide, and push off the other way. A jump cuts it short at any time.
                let along = flat(self.vel).dot(to);
                if along > 0.0 {
                    self.facing = to;
                }
                if (along > 0.0 || self.buffered(b::JUMP) || self.input.held(b::SHIELD)) && self.ground_options(false) {
                    return;
                }
                if along > s.run * 0.7 || self.frame > 30 {
                    self.set(if stick.length() > 0.5 { Action::Run } else { Action::Skid });
                }
            }
            Action::Skid => {
                if (self.buffered(b::JUMP) || self.frame > 6) && self.ground_options(true) {
                    return;
                }
                if self.input.held(b::DOWN) {
                    self.set(Action::Crouch);
                } else if self.frame > 6 && stick.length() > GO {
                    self.start_dash(stick);
                } else if self.frame >= 14 {
                    self.set(Action::Idle);
                }
            }
            Action::JumpSquat { short } => {
                let short = short || !self.input.held(b::JUMP);
                self.action = Action::JumpSquat { short };
                // Up smash and rise can come out of the crouch before leaving the ground.
                if self.special() {
                    return;
                }
                if self.buffered(b::ATTACK) && self.attack == Move::UpSmash {
                    self.eat(b::ATTACK);
                    return self.start_attack(Move::UpSmash, false);
                }
                if self.frame > s.jump_squat {
                    self.grounded = false;
                    self.vel.y = if short { s.short_hop } else { s.full_hop };
                    // Some ground speed carries into the jump, up to a little over air speed.
                    let v = flat(self.vel) * 0.85 + stick * s.air_speed * 0.6;
                    let v = v.clamp_length_max(s.air_speed * 1.7);
                    (self.vel.x, self.vel.z) = (v.x, v.y);
                    self.fast_fall = false;
                    self.set(Action::Air);
                    let ahead = stick.dot(self.facing);
                    self.hop = i8::from(ahead > 0.3) - i8::from(ahead < -0.3);
                    self.events.push(Cue::Jump);
                    // Asked for in the crouch or right now, it slides before he has left the floor.
                    if !self.buffered(b::ATTACK) {
                        self.air_dodge();
                    }
                }
            }
            Action::Air => {
                self.air_options();
            }
            Action::Fly => {
                let Some(f) = s.flight else { return self.set(Action::Air) };
                self.add_energy(-f.cost);
                // It gives out just short of empty. Only specials can black him out.
                if self.uses_energy() && self.energy < LEAST_FLIGHT {
                    return self.set(Action::Air);
                }
                if self.air_attack() || self.special() || self.air_dodge() {
                    return;
                }
                // Let go of jump to hover for a moment, press down to drop out of it.
                self.hover = if self.input.held(b::JUMP) || self.up > UP {
                    0
                } else {
                    self.hover + 1
                };
                let drop = self.hover > 0 && self.input.held(b::DOWN);
                if self.kind != Kind::Flyer && (drop || self.hover > HOVER) {
                    return self.set(Action::Air);
                }
                if stick.length() > 0.3 {
                    self.turn_to(stick);
                }
            }
            Action::AirDodge { .. } => {
                if self.frame >= 49 {
                    self.set(Action::Helpless);
                }
            }
            Action::Helpless => self.try_fast_fall(),
            Action::Land { lag } => {
                if self.frame >= lag {
                    self.set(Action::Idle);
                    self.ground_options(true);
                }
            }
            Action::Attack { m, air } => self.attacking(m, air, target),
            Action::Shield => {
                self.shield -= SHIELD_DRAIN;
                if self.shield <= 0.0 {
                    self.events.push(Cue::WornOut);
                    return self.break_shield();
                }
                if self.out_of_shield() {
                    return;
                }
                if self.c_low && self.buffered(b::ATTACK) {
                    self.eat(b::ATTACK);
                    self.set(Action::SpotDodge);
                    self.events.push(Cue::Dodge);
                } else if s.can_grab && (self.buffered(b::GRAB) || self.buffered(b::ATTACK)) {
                    if self.braced >= BRACED {
                        self.eat(b::GRAB);
                        self.eat(b::ATTACK);
                        self.face(stick);
                        self.set(Action::Grab);
                    }
                } else if self.input.held(b::DOWN) && self.last.held(b::DOWN) && self.since[5] < MOTION {
                    self.set(Action::SpotDodge);
                    self.events.push(Cue::Dodge);
                } else if stick.length() > 0.8 && self.last.stick().length() < 0.8 {
                    self.set(Action::Roll { dir: stick.normalize() });
                    self.events.push(Cue::Dodge);
                } else if !self.input.held(b::SHIELD) && self.frame >= SHIELD_LEAST {
                    self.lower();
                }
            }
            Action::ShieldStun { frames } => {
                if self.frame >= frames {
                    self.braced = 0;
                    if self.input.held(b::SHIELD) || self.buffered(b::ATTACK) || self.buffered(b::GRAB) {
                        self.set(Action::Shield);
                        self.frame = 8; // it was up already, so it does not dig in again
                    } else {
                        self.lower();
                    }
                }
            }
            Action::Lower => {
                if self.out_of_shield() {
                    return;
                }
                if self.frame >= LOWERING {
                    self.set(Action::Idle);
                    self.ground_options(true);
                }
            }
            Action::Parry => {
                self.set(Action::Idle);
                self.ground_options(true);
            }
            Action::Dizzy => {
                if self.frame as f32 + self.mash as f32 * 6.0 >= 220.0 {
                    self.shield = SHIELD_MAX * 0.75;
                    self.set(Action::Idle);
                }
            }
            Action::SpotDodge => {
                if self.frame >= 24 {
                    self.set(Action::Idle);
                }
            }
            Action::Roll { dir } => {
                // Whichever way it went, he comes out of it facing where he came from.
                if self.frame == ROLL_OVER {
                    self.facing = -dir;
                }
                if self.frame >= ROLL {
                    self.set(Action::Idle);
                }
            }
            Action::Grab => {
                if self.frame >= GRAB_TOTAL {
                    self.set(if self.grounded { Action::Idle } else { Action::Air });
                }
            }
            // The world drives these two together.
            Action::Holding { .. } | Action::Held => {}
            Action::Throwing { t } => {
                if self.frame >= t.total() {
                    self.set(if self.grounded { Action::Idle } else { Action::Air });
                }
            }
            Action::Hurt { frames, tumble } => {
                if self.frame < frames {
                    return;
                }
                if self.grounded {
                    self.set(Action::Idle);
                } else if !tumble {
                    self.set(Action::Air);
                } else {
                    // Out of hitstun but still tumbling: any action snaps out of it.
                    self.air_options();
                }
            }
            Action::Down => {
                if self.frame > 12 && (stick.length() > 0.6 || self.input.buttons != 0) || self.frame > 90 {
                    let dir = if stick.length() > 0.6 { stick.normalize() } else { Vec2::ZERO };
                    self.set(Action::GetUp { dir });
                }
            }
            Action::GetUp { .. } => {
                if self.frame >= 30 {
                    self.set(Action::Idle);
                }
            }
            Action::Tech { dir } => {
                if self.frame >= if dir == Vec2::ZERO { 24 } else { 34 } {
                    self.set(Action::Idle);
                }
            }
            Action::Ledge => self.on_ledge(),
            Action::Climb { from, to } => {
                let t = (self.frame as f32 / 26.0).min(1.0);
                let up = (t * 1.7).min(1.0);
                self.pos = Vec3::new(0.0, from.y + (to.y - from.y) * up, 0.0) + (from + (to - from) * t) * Vec3::new(1.0, 0.0, 1.0);
                if self.frame >= 30 {
                    self.pos = to;
                    self.grounded = true;
                    self.set(Action::Idle);
                }
            }
            Action::Blackout { .. } => {
                if self.frame >= BLACKOUT_FRAMES {
                    self.energy = START_ENERGY;
                    self.invuln = 40;
                    self.set(if self.grounded {
                        Action::GetUp { dir: Vec2::ZERO }
                    } else {
                        Action::Air
                    });
                }
            }
            Action::Respawn => {
                let ready = self.frame > 45 && (self.input.buttons & !b::TILT != 0 || stick.length() > 0.5);
                if ready || self.frame > 240 {
                    self.invuln = 120;
                    self.set(Action::Air);
                }
            }
            Action::Out => {}
        }
    }

    fn start_dash(&mut self, stick: Vec2) {
        let d = self.side(stick);
        self.facing = d;
        self.doubled = self.action == Action::Dash;
        self.against = 999;
        self.set(Action::Dash);
        let v = d * self.dashing();
        (self.vel.x, self.vel.z) = (v.x, v.y);
        self.events.push(Cue::Dash);
    }

    /// How fast a dash goes on the frames in which it picks up speed. Whoever was faster stays so.
    fn dashing(&self) -> f32 {
        let gain: &[f32] = if self.doubled { &PUSH_OFF } else { &PICK_UP };
        let top = self.stats().dash;
        let least = top * gain.get(self.frame as usize).copied().unwrap_or(1.0);
        flat(self.vel).dot(self.facing).clamp(least, top)
    }

    /// Left or right, and nothing in between: whatever comes next would keep him that way. How it looks to
    /// turn round is up to the body.
    fn turn_to(&mut self, dir: Vec2) {
        if dir.dot(self.right).abs() > 0.15 {
            self.facing = self.side(dir);
        }
    }

    /// Everything you can do from a neutral stance. `standing` is false in a dash or run.
    fn ground_options(&mut self, standing: bool) -> bool {
        if !self.grounded {
            return false;
        }
        let can_grab = self.stats().can_grab;
        if self.buffered(b::JUMP) {
            self.eat(b::JUMP);
            self.set(Action::JumpSquat { short: false });
            return true;
        }
        if self.special() {
            return true;
        }
        if can_grab && self.buffered(b::GRAB) {
            self.eat(b::GRAB);
            self.face(self.input.stick());
            self.set(Action::Grab);
            return true;
        }
        if self.input.held(b::SHIELD) && self.shield > 4.0 {
            if !standing {
                // Dug in out of a run: it stops him, facing the way the stick is held.
                let stick = self.input.stick();
                if stick.length() > 0.5 {
                    self.facing = self.side(stick);
                }
                self.events.push(Cue::Brake);
            }
            self.eat(b::SHIELD);
            self.set(Action::Shield);
            return true;
        }
        if self.buffered(b::ATTACK) {
            // A late neutral press waits for the dash to open up instead of becoming a lunge.
            if self.action == Action::Dash && self.frame < DASH_MOST && self.attack == Move::Jab1 {
                return true;
            }
            self.eat(b::ATTACK);
            self.start_attack(self.attack, false);
            return true;
        }
        if self.pressed(b::DOWN) && self.pos.y > 0.5 {
            self.drop_through = 12;
            self.grounded = false;
            self.set(Action::Air);
            return true;
        }
        false
    }

    fn air_options(&mut self) {
        if self.air_attack() || self.special() || self.air_grab() || self.air_dodge() {
            return;
        }
        let s = self.stats();
        if self.pressed(b::JUMP) && self.air_jumps > 0 && self.next_jump().is_none() {
            self.eat(b::JUMP);
            self.events.push(Cue::NoSignal);
        }
        if self.buffered(b::JUMP)
            && let Some((up, cost)) = self.next_jump()
        {
            self.eat(b::JUMP);
            self.air_jumps -= 1;
            self.add_energy(-cost);
            self.vel.y = up;
            let v = self.input.stick() * s.air_speed;
            (self.vel.x, self.vel.z) = (v.x, v.y);
            self.fast_fall = false;
            self.knock = Vec3::ZERO;
            self.set(Action::Air);
            if matches!(self.kind, Kind::Third | Kind::Ball) {
                self.flip = if v.dot(self.facing) < -0.01 { -1 } else { 1 };
            }
            self.events.push(Cue::AirJump);
            return;
        }
        if let Some(f) = s.flight.filter(|_| !self.spent) {
            // Hold jump to fly. With no jumps left, a fresh press takes off at once.
            let fresh = self.pressed(b::JUMP) && self.air_jumps == 0;
            let enough = !self.uses_energy() || self.energy > LEAST_FLIGHT * 2.0;
            if enough && (fresh || self.jump_held >= f.hold && self.air_time >= f.hold.saturating_sub(s.jump_squat)) {
                self.fast_fall = false;
                self.hover = 0;
                self.set(Action::Fly);
                self.events.push(Cue::FlyStart);
                return;
            }
        }
        self.try_fast_fall();
        if self.input.held(b::DOWN) && self.fast_fall {
            self.drop_through = 2;
        }
    }

    /// How fast up another jump in the air would go, and the energy it takes. None if there is none left, or
    /// not enough for it: a jump never blacks it out.
    pub fn next_jump(&self) -> Option<(f32, f32)> {
        let s = self.stats();
        if self.air_jumps == 0 {
            return None;
        }
        let (up, cost) = match self.kind {
            Kind::Ball => {
                let (up, cost) = ball::JUMPS[(s.air_jumps - self.air_jumps) as usize];
                (up * U, cost)
            }
            _ => (s.air_jump, 0.0),
        };
        (cost == 0.0 || self.energy > cost + 1.0).then_some((up, cost))
    }

    /// Down, once past the top of a jump, drops at full speed, attacking or not. Pressing it a few
    /// frames early still counts, unless that press was for dropping through a platform.
    fn try_fast_fall(&mut self) {
        let asked = self.since[5] < MOTION && self.since[5] < self.air_time;
        if asked && !self.fast_fall && !self.grounded && self.vel.y < 0.0 {
            self.fast_fall = true;
            self.events.push(Cue::FastFall);
        }
    }

    fn air_attack(&mut self) -> bool {
        if !self.buffered(b::ATTACK) {
            return false;
        }
        self.eat(b::ATTACK);
        use Move::*;
        let flying = self.action == Action::Fly && self.kind == Kind::Third;
        let m = match self.attack {
            UpTilt | UpSmash if flying => SkyArc,
            DownTilt | DownSmash if flying => SkyDrop,
            ForwardTilt | ForwardSmash if flying => SkyLance,
            _ if flying => SkySpin,
            UpTilt | UpSmash => Uair,
            DownTilt | DownSmash => {
                self.eat(b::DOWN); // that press was for this, not for a fast fall
                Dair
            }
            ForwardTilt | ForwardSmash if self.aim.dot(self.facing) < 0.0 => Bair,
            ForwardTilt | ForwardSmash => Fair,
            _ => Nair,
        };
        self.start_attack(m, true);
        true
    }

    /// Only catches somebody who is in the air too (`World::grabs`).
    fn air_grab(&mut self) -> bool {
        if !self.stats().can_grab || !self.buffered(b::GRAB) {
            return false;
        }
        self.eat(b::GRAB);
        self.face(self.input.stick());
        self.set(Action::Grab);
        true
    }

    fn air_dodge(&mut self) -> bool {
        if !self.buffered(b::SHIELD) || matches!(self.action, Action::Hurt { .. }) {
            return false;
        }
        self.eat(b::SHIELD);
        let stick = self.input.stick();
        let mut dir = Vec3::new(stick.x, 0.0, stick.y);
        let mut wave = None;
        if stick.length() > 0.3 {
            dir = dir.normalize();
            // Close to the ground this angles down on its own, so a jump into air dodge is a wavedash.
            if self.air_time < 9 || self.input.held(b::DOWN) {
                let speed = if self.up < 0.0 { WAVE_DIAGONAL } else { WAVE_STRAIGHT };
                wave = Some(Vec3::new(dir.x * speed, -WAVE_DOWN, dir.z * speed));
                dir = Vec3::new(dir.x * 0.95, -0.31, dir.z * 0.95);
            } else if self.input.held(b::JUMP) || self.up > UP {
                dir = Vec3::new(dir.x, 1.0, dir.z).normalize();
            }
        } else if self.input.held(b::DOWN) || self.air_time < 9 {
            dir = Vec3::NEG_Y;
        } else if self.up > UP {
            dir = Vec3::Y;
        }
        self.vel = wave.unwrap_or(dir * 3.1 * U);
        self.knock = Vec3::ZERO;
        self.fast_fall = false;
        self.set(Action::AirDodge { dir });
        self.events.push(Cue::Dodge);
        true
    }

    fn special(&mut self) -> bool {
        if !self.buffered(b::SPECIAL) {
            return false;
        }
        let m = self.attack;
        let spent = self.rushed && (m == Move::Rush || m == Move::Bolt && self.kind != Kind::Ball);
        if move_data(self.kind, m).is_none() || spent {
            return false;
        }
        self.eat(b::SPECIAL);
        if self.kind == Kind::Ball && m != Move::Rise && ball::signal(self) <= 0.0 {
            self.events.push(Cue::NoSignal);
            return false;
        }
        self.start_attack(m, !self.grounded);
        true
    }

    /// Face where the stick points. Nobody is turned toward the other by themselves: which way to face is
    /// up to the player, as in Smash.
    fn face(&mut self, stick: Vec2) {
        if stick.length() > 0.3 {
            self.facing = self.side(stick);
        }
    }

    fn start_attack(&mut self, m: Move, air: bool) {
        let Some(data) = move_data(self.kind, m) else { return };
        match m {
            Move::Bair | Move::Nair | Move::Uair | Move::Dair | Move::Bolt => {}
            _ => self.face(self.aim),
        }
        if data.energy > 0.0 {
            let special = matches!(m, Move::Bolt | Move::Rush | Move::Rise | Move::Discharge);
            let most = if special { data.energy } else { (self.energy - 1.0).max(0.0) };
            self.add_energy(-data.energy.min(most));
        }
        // Once until it stands again.
        let once = match self.kind {
            Kind::Third => m == Move::Rush,
            Kind::Ball => m == Move::Rush && !self.grounded,
            _ => false,
        };
        if once {
            self.rushed = true;
        }
        if matches!(m, Move::Rise | Move::Rush) {
            self.fast_fall = false;
        }
        self.facing = self.side(self.facing);
        self.hit_groups = 0;
        self.charge = 0;
        self.bounced = false;
        self.set(Action::Attack { m, air });
        self.events.push(Cue::Swing(m));
    }

    fn attacking(&mut self, m: Move, air: bool, target: Option<Vec3>) {
        let Some(d) = move_data(self.kind, m) else {
            return self.set(Action::Idle);
        };
        // Charging a smash.
        let holding = self.input.held(b::ATTACK) || Input::c_active(self.input.cstick());
        if d.charge_at > 0 && self.frame == d.charge_at && holding && self.charge < 60 {
            self.charge += 1;
            self.frame -= 1;
            return;
        }
        if let Some((f, fwd, up)) = d.push
            && self.frame == f
        {
            let v = self.facing * fwd * U;
            (self.vel.x, self.vel.z) = (v.x, v.y);
            self.vel.y += up * U;
        }
        if d.plant.is_some_and(|p| p.0 == self.frame) && self.grounded {
            self.events.push(Cue::Brake);
        }
        match m {
            Move::Jab1 | Move::Jab2 => {
                if self.buffered(b::ATTACK) && self.attack == Move::Jab1 && self.frame >= 7 && self.frame + 6 >= d.iasa.min(16) {
                    self.eat(b::ATTACK);
                    let next = if m == Move::Jab1 { Move::Jab2 } else { Move::Jab3 };
                    return self.start_attack(next, false);
                }
            }
            _ if self.kind == Kind::Ball && self.as_a_ball(m) => {}
            Move::Bolt if self.kind == Kind::Third && self.frame == 12 => self.events.push(Cue::Fire),
            Move::Rush if self.kind == Kind::Flyer => {
                if self.frame < 16 {
                    // Rears up first, so you can see it coming.
                    self.vel *= 0.85;
                    if self.frame < 11 {
                        self.vel.y += 0.02 * U;
                        if let Some(t) = target {
                            self.turn_to(flat(t - self.pos));
                        }
                    }
                } else if self.frame == 16 {
                    let ahead = Vec3::new(self.facing.x, -0.25, self.facing.y);
                    let to = target.map_or(ahead, |t| t + Vec3::Y * 0.35 - self.pos);
                    let level = flat(to).normalize_or_zero().dot(self.facing) > 0.5;
                    self.vel = if level { to.normalize_or(ahead) } else { ahead.normalize() } * 3.6 * U;
                } else if self.frame > 34 {
                    self.vel *= 0.86;
                }
            }
            Move::Rush => {
                if self.frame < 9 {
                    self.vel *= 0.8;
                } else if self.frame <= 19 {
                    if self.frame == 9 {
                        // Aims in 3D: toward the opponent if they are ahead, otherwise level.
                        let mut dir = Vec3::new(self.facing.x, 0.0, self.facing.y);
                        if let Some(t) = target {
                            let to = t - self.pos;
                            if to.length() < 9.0 && flat(to).normalize_or_zero().dot(self.facing) > 0.75 {
                                dir = to.normalize_or(dir);
                            }
                        }
                        if self.grounded && dir.y <= 0.15 {
                            dir.y = 0.0;
                        } else {
                            self.grounded = false;
                        }
                        self.vel = dir.normalize() * 4.6 * U;
                    }
                } else {
                    self.vel *= 0.86;
                }
                // Stays with whoever it hit.
                if self.hit_groups != 0 {
                    self.vel *= 0.55;
                }
            }
            // The third rides a bolt of lightning, bent by the stick as it goes.
            Move::Rise if self.kind == Kind::Third => {
                if self.frame == 1 && target.is_some_and(|t| (t - self.pos).length() < 2.4) {
                    // A step in, to take someone along.
                    let v = self.facing * 2.4 * U;
                    self.vel = Vec3::new(v.x, 0.0, v.y);
                } else if self.frame < 5 {
                    self.vel *= 0.8;
                } else if self.frame <= 17 {
                    self.grounded = false;
                    let s = self.input.stick() * RISE_STEER;
                    let want = Vec3::new(s.x, 1.0, s.y).normalize() * 3.9 * U;
                    self.vel = if self.frame == 5 { want } else { self.vel.lerp(want, 0.12) };
                } else {
                    self.vel *= 0.85;
                }
            }
            Move::SkySpin => self.vel *= 0.96,
            Move::SkyLance => {
                if self.frame == 5 {
                    let ahead = Vec3::new(self.facing.x, 0.0, self.facing.y);
                    let to = target.map_or(ahead, |t| t - self.pos);
                    let close = to.length() < 5.0 && flat(to).normalize_or_zero().dot(self.facing) > 0.6;
                    self.vel = if close { to.normalize_or(ahead) } else { ahead } * 3.4 * U;
                } else if self.frame < 5 {
                    self.vel *= 0.8;
                } else if self.frame > 13 {
                    self.vel *= 0.88;
                }
            }
            Move::SkyArc => {
                if self.frame == 3 {
                    self.vel.y = self.vel.y.max(0.0) + 1.9 * U;
                }
                self.vel *= 0.93;
            }
            Move::SkyDrop => {
                if self.frame < 9 {
                    self.vel *= 0.75;
                } else if self.frame == 9 {
                    self.vel = Vec3::new(self.facing.x * 1.1, -4.4, self.facing.y * 1.1) * U;
                } else if self.frame > 34 {
                    self.vel *= 0.8;
                } else if self.pos.y < -0.6 {
                    // Missed the stage: pull out of it while there is still a way back.
                    self.frame = 35;
                }
            }
            Move::Rise => {
                if self.frame == 6 {
                    let s = self.input.stick() * 2.2 * U;
                    self.grounded = false;
                    self.vel = Vec3::new(s.x, 4.4 * U, s.y);
                }
            }
            Move::Discharge if self.kind == Kind::Third && self.frame == 14 => {
                let spent = (self.energy - 20.0).max(0.0);
                self.energy -= spent;
                self.events.push(Cue::Discharge(spent));
            }
            _ => {}
        }
        if matches!(m, Move::Nair | Move::Fair | Move::Bair | Move::Uair | Move::Dair) && !self.aloft() {
            self.try_fast_fall();
        }
        if self.frame >= d.interrupt_at(self.hit_groups) {
            let grounded = self.grounded;
            if grounded && !air {
                if self.ground_options(true) {
                    return;
                }
                // Off after them, without waiting for the last of the swing.
                let stick = self.input.stick();
                if stick.length() > GO {
                    return self.start_dash(stick);
                }
            } else if !grounded && m != Move::Rise {
                self.air_options();
                if !matches!(self.action, Action::Attack { .. }) || self.frame == 0 {
                    return;
                }
            }
        }
        if self.frame >= d.total {
            self.set(match (self.grounded, m) {
                (true, _) => Action::Idle,
                // Rise is the recovery move: nothing after it until you land.
                (false, Move::Rise) => Action::Helpless,
                (false, m) if m.sky() => Action::Fly,
                _ => Action::Air,
            });
        }
    }

    /// The attacks that are the whole ball. False for the others.
    fn as_a_ball(&mut self, m: Move) -> bool {
        let ahead = Vec3::new(self.facing.x, 0.0, self.facing.y);
        // The first moment after it has hit somebody, and only once.
        let struck = self.hit_groups != 0 && !self.bounced;
        // Rolled off somebody or a platform and past the edge: it opens up, or it could only watch itself fall.
        if matches!(m, Move::Rush | Move::Discharge)
            && self.frame > 10
            && !self.grounded
            && !self.arena.walled
            && !self.arena.over_main(self.pos)
        {
            self.vel.x *= 0.6;
            self.vel.z *= 0.6;
            self.set(Action::Air);
            return true;
        }
        match m {
            // The wormhole. What it does to others is up to the world.
            Move::Bolt => {
                let wanted = self.charge < ball::OPEN.0 || self.input.held(b::SPECIAL) && self.energy > 4.0;
                if self.frame == ball::OPENS && wanted && self.charge < ball::OPEN.1 {
                    self.charge += 1;
                    self.frame -= 1;
                    self.add_energy(-0.18_f32.min((self.energy - 1.0).max(0.0)));
                }
                if !self.grounded {
                    self.vel.x *= 0.96;
                    self.vel.z *= 0.96;
                    self.vel.y = self.vel.y.max(-1.1 * U);
                    self.fast_fall = false;
                }
            }
            Move::Rush => {
                if self.frame < 6 {
                    self.vel.x *= 0.8;
                    self.vel.z *= 0.8;
                } else if self.frame == 6 {
                    let v = ahead * 3.0 * U;
                    (self.vel.x, self.vel.z) = (v.x, v.z);
                } else if self.frame > 28 {
                    self.vel.x *= 0.91;
                    self.vel.z *= 0.91;
                }
                // Out of it with a jump, with all its speed.
                if self.grounded && self.frame > 9 && self.buffered(b::JUMP) {
                    self.eat(b::JUMP);
                    self.set(Action::JumpSquat { short: false });
                }
            }
            Move::Discharge => {
                if self.frame == 8 && self.input.held(b::SPECIAL) && self.charge < 50 && self.energy > 4.0 {
                    self.charge += 1;
                    self.frame -= 1;
                    self.add_energy(-0.22);
                } else if self.frame == 10 {
                    self.events.push(Cue::Fire);
                    let v = ahead * (2.1 + self.charge as f32 * 0.036) * U;
                    (self.vel.x, self.vel.z) = (v.x, v.z);
                } else if self.frame > 30 {
                    self.vel.x *= 0.91;
                    self.vel.z *= 0.91;
                }
                if self.frame > 14 && self.grounded && self.buffered(b::JUMP) {
                    self.eat(b::JUMP);
                    self.set(Action::JumpSquat { short: false });
                }
            }
            // Up, over, and down on them. Only where there is a floor: past the edge it opens up again, to steer back.
            Move::Rise => {
                if self.frame < 6 {
                    self.vel *= 0.7;
                } else if self.frame == 6 {
                    let s = self.input.stick() * 1.7 * U;
                    self.grounded = false;
                    self.vel = Vec3::new(s.x, 3.4 * U, s.y);
                } else if (ball::TOP..ball::DROPS).contains(&self.frame) {
                    self.vel *= 0.62;
                } else if self.frame == ball::DROPS {
                    if self.pos.y < 0.0 || !self.arena.over_main(self.pos) {
                        self.set(Action::Helpless);
                        return true;
                    }
                    self.vel = ahead * 0.35 * U - Vec3::Y * 4.4 * U;
                } else if self.frame == ball::DROPPING && !self.grounded {
                    if self.pos.y < -0.5 {
                        self.set(Action::Helpless);
                        return true;
                    }
                    self.frame -= 1;
                }
                if self.frame >= ball::TOP && self.input.held(b::DOWN) {
                    self.drop_through = 2; // right down to the floor
                }
            }
            Move::Dair => {
                if struck {
                    self.bounced = true;
                    self.vel = Vec3::Y * 2.5 * U;
                } else if self.frame < 11 {
                    self.vel *= 0.8;
                } else if self.frame == 11 {
                    self.vel = ahead * 0.4 * U - Vec3::Y * 3.8 * U;
                    self.fast_fall = true;
                }
            }
            _ => return false,
        }
        true
    }

    pub fn break_shield(&mut self) {
        self.shield = 0.0;
        self.mash = 0;
        self.set(Action::Dizzy);
        self.vel = Vec3::ZERO;
    }

    fn on_ledge(&mut self) {
        let Disc { at, radius, .. } = self.perch;
        let out = flat(self.pos - at).normalize_or(Vec2::X);
        let stick = self.input.stick();
        let to_stage = -stick.dot(out);
        if self.pressed(b::JUMP) {
            self.eat(b::JUMP);
            self.leave_ledge();
            self.vel = Vec3::new(-out.x * 0.55 * U, self.stats().full_hop, -out.y * 0.55 * U);
            self.invuln = 12;
            self.events.push(Cue::Jump);
        } else if self.frame > 8 && (to_stage > 0.4 || self.up > UP || self.pressed(b::SHIELD) || self.pressed(b::ATTACK)) {
            let edge = out * (radius - 1.1).max(radius * 0.4);
            let to = at + Vec3::new(edge.x, 0.0, edge.y);
            self.set(Action::Climb { from: self.pos, to });
        } else if self.frame > 8 && (to_stage < -0.6 || self.pressed(b::DOWN)) || self.frame > 300 {
            self.leave_ledge();
        }
    }

    fn leave_ledge(&mut self) {
        self.ledge_cooldown = 30;
        self.air_jumps = self.stats().air_jumps;
        self.vel = Vec3::ZERO;
        self.fast_fall = false;
        self.set(Action::Air);
    }

    // --- motion --------------------------------------------------------------

    fn physics(&mut self) {
        let s = self.stats();
        self.prev = self.pos;
        let was = self.ecb;
        self.ecb = Ecb::of(self);
        if matches!(
            self.action,
            Action::Held | Action::Out | Action::Respawn | Action::Climb { .. } | Action::Ledge
        ) {
            self.vel = Vec3::ZERO;
            self.knock = Vec3::ZERO;
            return;
        }
        let stick = self.input.stick();
        let mut v = flat(self.vel);
        if self.grounded {
            let slide = |v: Vec2, k: f32| approach2(v, Vec2::ZERO, s.traction * k);
            // Pick up speed the way it faces, less and less toward the top, and lose any sideways slide.
            let push = |v: Vec2, top: f32, gain: f32| {
                let along = v.dot(self.facing);
                let rate = gain * (1.0 - (along / top.max(1e-4)).clamp(0.0, 1.0) * 0.75);
                self.facing * approach(along, top, rate) + approach2(v - self.facing * along, Vec2::ZERO, s.traction * 2.8)
            };
            v = match self.action {
                Action::Walk => push(v, s.walk * (stick.length() / GO).min(1.0), s.traction * 2.2),
                Action::Dash if self.frame as usize <= if self.doubled { PUSH_OFF.len() } else { PICK_UP.len() } => {
                    self.facing * self.dashing()
                }
                Action::Dash if stick.length() > 0.3 || self.frame < DASH_LEAST => push(v, s.run, s.traction * 2.0),
                Action::Dash => slide(v, 4.5),
                Action::Run => push(v, s.run, s.traction * 2.0),
                Action::RunTurn { to } => approach2(v, to * s.run, s.traction * 2.4),
                Action::Roll { dir } => dir * glide(self.frame, 24, 31.5 * U),
                Action::Tech { dir } => dir * glide(self.frame, 26, 24.0 * U),
                Action::GetUp { dir } => {
                    if (3..20).contains(&self.frame) {
                        dir * 1.4 * U
                    } else {
                        Vec2::ZERO
                    }
                }
                // Not what a blow pushes back: a shield is 8 frames old when it comes out of one.
                Action::Shield if self.frame < 8 => slide(v, BRAKE),
                Action::Skid | Action::Shield | Action::Lower | Action::JumpSquat { .. } => slide(v, 1.3),
                Action::Attack { m: Move::Rush, .. } => v,
                Action::Attack { m: Move::Discharge, .. } if self.kind == Kind::Ball && self.frame > 9 => v,
                Action::Attack { m, .. } => {
                    let plant = move_data(self.kind, m).and_then(|d| d.plant);
                    slide(v, plant.filter(|p| self.frame >= p.0).map_or(1.0, |p| p.1))
                }
                _ => slide(v, 1.0),
            };
            self.vel = Vec3::new(v.x, 0.0, v.y);
        } else {
            match self.action {
                Action::Fly => {
                    let f = s.flight.expect("only fliers fly");
                    v = approach2(v, stick * f.speed, f.accel);
                    let up = match (self.input.held(b::DOWN), self.input.held(b::JUMP) || self.up > UP) {
                        (true, _) if self.kind == Kind::Flyer && self.pos.y < 0.5 => 0.0,
                        (true, _) => f.sink,
                        // Sinks back under its ceiling if something put it above.
                        _ if self.pos.y > f.ceiling + 0.1 => f.sink * 0.5,
                        (_, true) if self.pos.y < f.ceiling => f.rise,
                        _ => 0.0,
                    };
                    self.vel.y = approach(self.vel.y, up, f.accel);
                }
                Action::AirDodge { .. } => {
                    self.vel *= 0.92;
                    v = flat(self.vel);
                    if self.frame > 29 {
                        self.vel.y -= s.gravity;
                    }
                }
                // Over the top and down again, it goes just where it is thrown.
                Action::Attack { m: Move::Rise, .. } if self.kind == Kind::Ball && self.frame >= ball::TOP => {}
                Action::Attack { m: Move::Rush, .. }
                    if self.frame <= 24 && self.kind != Kind::Ball || (self.kind == Kind::Flyer && self.frame <= 36) => {}
                // Holding on to somebody, both hang there.
                Action::Holding { .. } | Action::Throwing { .. } => {
                    self.vel *= 0.8;
                    v = flat(self.vel);
                }
                // Lightning does not fall until it is spent.
                Action::Attack { m: Move::Rise, .. } if self.kind == Kind::Third && self.frame <= 24 => {}
                Action::Attack { m, .. } if m.sky() => {
                    if m == Move::SkySpin {
                        v = approach2(v, stick * s.air_speed, s.air_accel);
                    }
                }
                // The flyer's leaves hold it up while it attacks.
                Action::Attack { .. } if self.aloft() => {
                    v = approach2(v, Vec2::ZERO, s.air_accel * 0.5);
                    self.vel.y = approach(self.vel.y, 0.0, s.gravity);
                }
                _ => {
                    let free = match self.action {
                        Action::Hurt { frames, .. } => self.frame >= frames,
                        Action::Blackout { .. } | Action::Dizzy => false,
                        _ => true,
                    };
                    if free {
                        let top = if self.action == Action::Helpless {
                            s.air_speed * 0.7
                        } else {
                            s.air_speed
                        };
                        if stick.length() > 0.0 {
                            // Speed from a dash fades by itself. Steering against it is what brakes.
                            let fading = v.length() > top && v.normalize().dot(stick) > 0.5;
                            v = approach2(v, stick * top, if fading { AIR_FRICTION } else { s.air_accel });
                        } else {
                            v = approach2(v, Vec2::ZERO, AIR_FRICTION);
                        }
                    }
                    let terminal = if self.fast_fall { s.fast_fall } else { s.fall };
                    self.vel.y = if self.dragged > 0 {
                        self.vel.y // set by whoever holds it
                    } else if self.fast_fall {
                        -s.fast_fall
                    } else {
                        (self.vel.y - if free { s.gravity } else { s.heft }).max(-terminal)
                    };
                }
            }
            (self.vel.x, self.vel.z) = (v.x, v.y);
        }
        // Knockback fades by a fixed amount each frame, whichever way it points.
        let k = self.knock.length();
        if k > 0.0 {
            let fade = if self.grounded { s.traction * 1.2 } else { 0.051 * U };
            self.knock *= (k - fade).max(0.0) / k;
        }
        let mut next = self.pos + self.vel + self.knock + self.wind;
        if self.grounded {
            next.y = self.pos.y;
            if self.knock.y > 0.0 {
                self.grounded = false;
            } else if !self.arena.supported(next) && !matches!(self.action, Action::JumpSquat { .. }) {
                // Shields, attacks and stuns stop at the edge. Dashing goes over it.
                let careful = matches!(
                    self.action,
                    Action::Attack { .. }
                        | Action::Land { .. }
                        | Action::Shield
                        | Action::Lower
                        | Action::Parry
                        | Action::ShieldStun { .. }
                        | Action::Roll { .. }
                        | Action::GetUp { .. }
                        | Action::Tech { .. }
                        | Action::Idle
                        | Action::Grab
                        | Action::Holding { .. }
                        | Action::Throwing { .. }
                        | Action::SpotDodge
                        | Action::Down
                        | Action::Blackout { .. }
                );
                // But nobody stands on air, wherever a jump or a hold has left them.
                let stops = careful && self.arena.supported(self.pos);
                // The round one rolls up to the edge, not over it.
                let over = matches!(self.action, Action::Attack { m: Move::Rush, .. }) && self.kind != Kind::Ball;
                if stops && !over {
                    next = self.pos;
                    self.vel = Vec3::ZERO;
                } else {
                    self.grounded = false;
                    if !matches!(self.action, Action::Attack { .. } | Action::Hurt { .. } | Action::Dizzy) {
                        self.set(Action::Air);
                    }
                }
            }
        }
        if !self.grounded {
            if self.arena.keep_out(self.pos, &mut next, &was, &self.ecb) {
                self.vel.y = self.vel.y.min(0.0);
                self.knock.y = self.knock.y.min(0.0);
                self.wall_tech(flat(self.pos).normalize_or(Vec2::Y));
            }
            let flying = self.aloft() && matches!(self.action, Action::Fly | Action::Attack { .. });
            if flying && next.y < 0.25 && self.arena.over_main(next) && self.pos.y > -0.35 {
                next.y = 0.25;
                self.vel.y = self.vel.y.max(0.0);
            }
            let falling = next.y <= self.pos.y;
            let (from, to) = (self.pos + Vec3::Y * was.low, next + Vec3::Y * self.ecb.low);
            if falling && let Some(y) = self.arena.landing(from, to, self.ecb.lip, self.drop_through > 0) {
                // The feet are there already. The rest of him comes down to where he stands.
                self.body.drop(y - next.y);
                next.y = y;
                self.pos = next;
                return self.land();
            }
        }
        if let Some(back) = self.arena.fence(&mut next) {
            // Bounce off the yard wall when launched into it.
            if !self.wall_tech(back) {
                let push = flat(self.knock).dot(-back).max(0.0) * 1.5;
                self.knock += Vec3::new(back.x, 0.0, back.y) * push;
            }
        }
        self.pos = next;
        if !self.grounded && !self.aloft() && !self.arena.walled {
            self.try_ledge();
        }
    }

    /// Caught himself on a wall, or under a floor: he lets go of it with the launch gone.
    fn wall_tech(&mut self, back: Vec2) -> bool {
        let launched = matches!(self.action, Action::Hurt { tumble: true, .. }) && self.knock.length() > 0.5 * U;
        if self.grounded || !launched || self.tech > TECH_WINDOW {
            return false;
        }
        self.tech = 999;
        self.eat(b::SHIELD); // or it would be an air dodge as well
        self.knock = Vec3::ZERO;
        self.vel = Vec3::new(back.x, 0.0, back.y) * 0.4 * U;
        self.invuln = self.invuln.max(14);
        self.set(Action::Air);
        self.events.push(Cue::Tech);
        true
    }

    fn land(&mut self) {
        let impact = self.vel.y + self.knock.y;
        self.grounded = true;
        self.ecb = Ecb::standing(self.kind);
        self.fast_fall = false;
        self.air_jumps = self.stats().air_jumps;
        self.vel.y = 0.0;
        self.knock.y = 0.0;
        self.events.push(Cue::Land);
        match self.action {
            Action::Attack { m: Move::Rise, .. } => {
                if self.kind == Kind::Ball && self.frame >= ball::DROPS {
                    self.events.push(Cue::Slam);
                }
                let lag = move_data(self.kind, Move::Rise).map_or(16, |d| d.landing_lag);
                self.set(Action::Land { lag });
            }
            // Rolls on, or goes on drawing them in.
            Action::Attack {
                m: m @ (Move::Rush | Move::Discharge | Move::Bolt),
                air: true,
            } if self.kind == Kind::Ball => {
                self.action = Action::Attack { m, air: false };
            }
            Action::Attack { m, air: true } => {
                let d = move_data(self.kind, m).unwrap_or(move_data(Kind::Third, Move::Nair).unwrap());
                let auto = self.frame < d.auto_cancel.0 || self.frame > d.auto_cancel.1;
                let lag = if auto { 4 } else { d.landing_lag.max(4) };
                self.set(Action::Land { lag });
            }
            Action::Attack { .. } => {}
            Action::Grab => self.set(Action::Land { lag: GRAB_LAG }),
            Action::AirDodge { .. } => self.set(Action::Land { lag: 10 }), // keeps its speed: the wavedash
            Action::Helpless => self.set(Action::Land { lag: 14 }),
            Action::Hurt { tumble: true, .. } => {
                if self.tech <= TECH_WINDOW {
                    self.tech = 999;
                    self.knock = Vec3::ZERO;
                    self.vel = Vec3::ZERO;
                    let st = self.input.stick();
                    let dir = if st.length() > 0.5 { st.normalize() } else { Vec2::ZERO };
                    self.set(Action::Tech { dir });
                    self.events.push(Cue::Tech);
                } else {
                    self.set(Action::Down);
                }
            }
            Action::Hurt { .. } | Action::Blackout { .. } | Action::Dizzy => {}
            _ => self.set(Action::Land {
                lag: if impact < -3.0 * U { 5 } else { 4 },
            }),
        }
    }

    fn try_ledge(&mut self) {
        let falling = self.vel.y + self.knock.y < 0.0;
        let can = matches!(self.action, Action::Air | Action::Helpless | Action::Fly)
            || matches!(self.action, Action::Attack { m: Move::Rise, .. } if self.frame > 12);
        if !can || !falling || self.ledge_cooldown > 0 || self.input.held(b::DOWN) {
            return;
        }
        let stick = self.input.stick();
        let reach = |d: &Disc| {
            let f = flat(self.pos - d.at);
            let hands = self.pos.y + self.stats().height - d.at.y;
            // Around platforms there is a fight going on, so there you have to mean it.
            let meant = d.at == Vec3::ZERO || stick.dot(-f.normalize_or_zero()) > 0.4;
            meant && (-0.05..0.95).contains(&(f.length() - d.radius)) && (-0.5..0.75).contains(&hands)
        };
        let Some(d) = self.arena.ledges().find(reach) else { return };
        let out = flat(self.pos - d.at).normalize();
        let edge = out * (d.radius + 0.3);
        self.pos = d.at + Vec3::new(edge.x, 0.1 - self.stats().height, edge.y);
        self.perch = d;
        self.facing = -out;
        self.vel = Vec3::ZERO;
        self.knock = Vec3::ZERO;
        self.invuln = 34;
        self.set(Action::Ledge);
    }

    // --- being hit -----------------------------------------------------------

    /// Melee's knockback formula. `growth` and `base` are in percent and units.
    pub fn knockback(&self, damage: f32, base: f32, growth: f32) -> f32 {
        let p = self.percent + damage;
        let w = 200.0 / (self.stats().weight + 100.0);
        ((p / 10.0 + p * damage / 20.0) * w * 1.4 + 18.0) * growth / 100.0 + base
    }

    /// `away` is the horizontal direction from attacker to target.
    pub fn hurt(&mut self, damage: f32, angle: f32, base: f32, growth: f32, away: Vec2) {
        let caught = self.helpless();
        self.strung = if caught { self.strung.saturating_add(1) } else { 1 };
        self.strung_damage = if caught { self.strung_damage + damage } else { damage };
        // A light hit on someone lying down lifts them to their feet, wide open: the jab reset.
        let lying = self.action == Action::Down;
        let mut kb = self.knockback(damage, base, growth);
        if self.action == Action::Crouch {
            kb *= 2.0 / 3.0;
        }
        if matches!(self.action, Action::Blackout { .. }) {
            self.energy = START_ENERGY; // a hit wakes you up
        }
        self.percent = (self.percent + damage).min(999.0);
        let a = angle.to_radians();
        let mut dir = Vec3::new(away.x * a.cosine(), a.sine(), away.y * a.cosine());
        if self.grounded && dir.y < 0.0 {
            dir.y = -dir.y * 0.8; // spiked into the floor: bounce
        }
        let speed = kb * 0.03 * U;
        self.nudged = 0.0;
        self.foreseen = if self.pushed <= FORESIGHT { self.leaning() } else { Vec3::ZERO };
        self.dragged = 0;
        self.knock = dir.normalize_or(Vec3::Y) * speed;
        self.vel = Vec3::ZERO;
        self.fast_fall = false;
        let tumble = kb >= 80.0;
        // Whatever shield was for before, this is another landing.
        self.tech = 999;
        if self.knock.y > 0.0 && (kb > 32.0 || !self.grounded) {
            self.grounded = false;
        } else if self.grounded {
            self.knock.y = 0.0;
        }
        let least = if lying && !tumble { RESET } else { 0 };
        self.set(Action::Hurt {
            frames: ((kb * 0.4) as u16).max(least),
            tumble,
        });
    }

    /// Which way the stick asks to go, with jump for up and down for down.
    fn leaning(&self) -> Vec3 {
        let s = self.input.stick();
        let lift = f32::from(self.input.held(b::JUMP)).max(self.up) - f32::from(self.input.held(b::DOWN));
        Vec3::new(s.x, lift.max(-1.0), s.y).clamp_length_max(1.0)
    }

    /// The stick was pushed somewhere new on this frame.
    fn pushes(&self) -> bool {
        let (now, before) = (self.input.stick(), self.last.stick());
        let stick = now.length() > 0.7 && (before.length() < 0.7 || now.dot(before) < 0.5);
        stick || self.up_push || self.pressed(b::DOWN) || self.pressed(b::JUMP)
    }

    /// Smash DI: each push during the freeze moves the victim a little, up to [`PUSHES`] for a hit.
    pub fn wriggle(&mut self) {
        // The push that saw it coming counts as soon as the hit lands.
        let saw = std::mem::take(&mut self.foreseen);
        let push = if self.pushed == 0 { self.leaning() } else { saw };
        if !matches!(self.action, Action::Hurt { .. }) || push.length() < 0.7 {
            return;
        }
        let worth = if self.flail > FLAILING { FLAIL_WORTH } else { 1.0 };
        let step = worth.min(PUSHES - self.nudged);
        if step > 0.0 {
            let way = push.normalize();
            self.nudged += step;
            self.shove(way * step * PUSH);
        }
    }

    /// Move by `by`, but not through anything.
    fn shove(&mut self, mut by: Vec3) {
        if self.grounded {
            by.y = 0.0;
        }
        let mut to = self.pos + by;
        if self.grounded && !self.arena.supported(to) {
            return;
        }
        if !self.grounded {
            self.arena.keep_out(self.pos, &mut to, &self.ecb, &self.ecb);
            if let Some(y) = self.arena.landing(self.pos, to, 0.0, false) {
                to.y = y + 0.01;
            }
        }
        self.arena.fence(&mut to);
        self.pos = to;
    }

    /// As the freeze ends, a held stick moves the victim half a push, either stick will do, and bends
    /// the launch by up to 18 degrees.
    pub fn influence(&mut self) {
        let Action::Hurt { .. } = self.action else { return };
        let (want, c) = (self.leaning(), self.input.cstick());
        let drift = if c.length() > 0.6 {
            Vec3::new(self.right.x * c.x, c.y, self.right.y * c.x)
        } else {
            want
        };
        self.shove(drift * DRIFT * PUSH);
        // Both pushes on one hit of a long move: seen coming, so out of its hold.
        if self.dragged > 0
            && self.nudged >= PUSHES
            && let Some(way) = want.try_normalize()
        {
            self.dragged = 0;
            self.vel = way * 1.7 * U + Vec3::Y * 0.5 * U;
            self.action = Action::Hurt { frames: 3, tumble: false };
            self.events.push(Cue::Slip);
            return;
        }
        let Some(dir) = self.knock.try_normalize() else { return };
        let side = want - dir * want.dot(dir);
        if side.length() > 0.05 {
            let axis = dir.cross(side).normalize();
            let turn = Quat::from_axis_angle(axis, 18f32.to_radians() * side.length());
            self.knock = turn * self.knock;
        }
    }
}

pub fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
