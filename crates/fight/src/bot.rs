//! A simple scripted opponent. A trained agent only has to implement [`Policy`] to replace it.

use crate::ball;
use crate::data::U;
use crate::data::move_data;
use crate::fighter::{Action, Fighter, flat};
use crate::{Input, Kind, Move, World, button as b};
use glam::{Vec2, Vec3};

pub trait Policy {
    fn act(&mut self, world: &World, me: usize) -> Input;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Stands there. For practising combos.
    Dummy,
    Easy,
    Normal,
    Hard,
}

pub struct Bot {
    pub level: Level,
    seed: u32,
    plan: Plan,
    left: u16,
    last: u8,
    /// Frames spent walking up to a heavy blow.
    wait: u16,
    /// Hits in the string it is in the middle of, and whether it means to go on with it.
    string: u8,
    chase: bool,
    /// How it holds the stick while it is hit: 1 away, -1 toward.
    lean: f32,
    /// Coming down out of a launch: whether it means to tech, and which way.
    fall: Option<(bool, f32)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plan {
    Wait,
    Approach,
    /// In and out of reach, to be hard to read.
    Sway,
    Retreat,
    Stab,
    Heavy,
    Grab,
    Block,
    Dodge,
    /// Out of the way of an attack, to hit whoever missed.
    Step,
    Leap,
    Shoot,
    /// The round one's: the wormhole, for as long as they are on their way into it.
    Swallow,
    /// The round one's: at them along the ground, wound up first or not.
    Roll(bool),
    Fly,
    /// Go up after someone in the air.
    Hunt,
    /// The flyer's own: hold a height above the target, or dive at it.
    Hover(f32),
    Swoop,
    /// Hang low and still after a dive. This is when to hit it.
    Rest,
}

impl Bot {
    pub fn new(level: Level, seed: u32) -> Self {
        Self {
            level,
            seed: seed | 1,
            plan: Plan::Wait,
            left: 40,
            last: 0,
            wait: 0,
            string: 0,
            chase: false,
            lean: 1.0,
            fall: None,
        }
    }

    fn roll(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    /// Buttons act on press, so let go for a frame between presses.
    fn tap(&self, btn: u8) -> u8 {
        if self.last & btn != 0 { 0 } else { btn }
    }

    fn choose(&mut self, world: &World, me: usize) {
        let (f, o) = (&world.fighters[me], &world.fighters[1 - me]);
        let gap = flat(o.pos - f.pos).length();
        let r = self.roll();
        // The robot has no tricks to wait for, so it keeps coming.
        let robot = matches!(f.kind, Kind::Robot | Kind::Flyer);
        let pace = match self.level {
            Level::Hard if robot => 0.15,
            Level::Hard => 0.45,
            Level::Normal if robot => 0.4,
            Level::Normal => 1.0,
            _ => 1.9,
        };
        let flier = f.kind == Kind::Third;
        // The robots are too slow to make much of it, and the flying one is hardly ever on the ground.
        let steps = flier && o.kind != Kind::Flyer;
        let above = o.pos.y - f.pos.y > 0.9 && !o.grounded;
        let eager = match self.level {
            Level::Hard if o.kind == Kind::Flyer => 0.35,
            Level::Hard => 0.75,
            Level::Normal => 0.6,
            _ => 0.8,
        };
        (self.plan, self.left) = if flier && above && gap < 8.0 && f.energy > 45.0 && r < eager {
            (Plan::Fly, 100)
        } else if above && gap < 5.0 && r < eager {
            (Plan::Hunt, 40)
        } else if f.kind == Kind::Ball
            && (2.2..7.5).contains(&gap)
            && f.energy > 34.0
            && !f.rushed
            && ball::signal(f) > 0.3
            && flat(o.pos).length() < o.arena.radius - 1.0
            && self.roll() < 0.3
        {
            // Roll at them, wind up for it, or have them come here.
            let k = self.roll();
            match k {
                _ if gap < 3.6 && (k < 0.4 || !f.grounded) => (Plan::Swallow, 54),
                k if k < 0.7 => (Plan::Roll(false), 30),
                _ => (Plan::Roll(true), 30),
            }
        } else if above && gap < 5.0 {
            // Keep moving under it, or wait behind a shield.
            (if self.roll() < 0.3 { Plan::Block } else { Plan::Sway }, 20)
        } else if gap > 6.0 {
            match r {
                r if flier && r < 0.3 && f.energy > 40.0 => (Plan::Shoot, 30),
                r if flier && r < 0.45 && f.energy > 52.0 => (Plan::Fly, 60),
                r if r < 0.85 => (Plan::Approach, 24),
                _ => (Plan::Wait, 14),
            }
        } else if gap > 2.1 {
            match r {
                r if r < 0.48 => (Plan::Approach, 14),
                r if r < 0.58 => (Plan::Sway, 26),
                // Out of reach, and in from there.
                r if r < 0.66 => (if steps { Plan::Step } else { Plan::Approach }, 14),
                r if r < 0.82 => (Plan::Leap, 34),
                r if r < 0.93 => (Plan::Heavy, 20),
                _ => (Plan::Wait, 10),
            }
        } else {
            match r {
                // Hurt enough to be finished.
                r if o.percent > 95.0 && r < 0.3 => (Plan::Heavy, 20),
                r if r < 0.34 => (Plan::Stab, 24),
                r if r < 0.54 && f.stats().can_grab => (Plan::Grab, 16),
                r if r < 0.54 => (Plan::Stab, 30),
                r if r < 0.68 => (Plan::Heavy, 20),
                r if r < 0.80 => (Plan::Block, 26),
                r if r < 0.88 => (
                    if steps {
                        Plan::Step
                    } else if robot {
                        Plan::Stab
                    } else {
                        Plan::Retreat
                    },
                    12,
                ),
                _ => (Plan::Retreat, 18),
            }
        };
        if matches!(self.plan, Plan::Wait | Plan::Sway | Plan::Retreat) {
            self.left = (self.left as f32 * pace) as u16 + 2;
        } else if self.level == Level::Easy && self.plan != Plan::Hunt && self.roll() < 0.2 {
            (self.plan, self.left) = (Plan::Wait, 34);
        }
    }
}

impl Bot {
    /// The flying robot keeps out of reach, circles, and comes down feet first.
    fn fly(&mut self, world: &World, me: usize) -> Input {
        let (f, o) = (&world.fighters[me], &world.fighters[1 - me]);
        let to = flat(o.pos - f.pos);
        let (gap, dir) = (to.length(), to.normalize_or(f.facing));
        let edge = flat(f.pos).length();
        let home = -flat(f.pos).normalize_or(Vec2::X);
        if matches!(f.action, Action::Dizzy | Action::Down | Action::Hurt { .. }) {
            self.last = if world.time.is_multiple_of(9) { b::ATTACK } else { 0 };
            return Input::new(home, Vec2::ZERO, self.last);
        }
        if !matches!(self.plan, Plan::Hover(_) | Plan::Swoop | Plan::Stab | Plan::Rest) {
            self.left = 0; // just up from the ground
        }
        // Slip away from an attack that is on its way, some of the time.
        let threat = matches!(o.action, Action::Attack { .. }) && o.frame == 4 && to.length() < 2.8;
        let sharp = match self.level {
            Level::Hard => 0.85,
            Level::Normal => 0.6,
            _ => 0.05,
        };
        if threat && f.action == Action::Fly && f.lift > 15.0 && edge < f.arena.radius - 2.0 && self.roll() < sharp {
            self.last = b::SHIELD | b::JUMP;
            return Input::new(if edge > 5.0 { home } else { -dir }, Vec2::ZERO, self.last);
        }
        // Someone has come up to it: fight back.
        let close = to.length() < 2.1 && (o.pos.y - f.pos.y).abs() < 1.8 && !o.intangible();
        let quick = match self.level {
            Level::Hard => 0.5,
            Level::Normal => 0.35,
            _ => 0.03,
        };
        if close && f.action == Action::Fly && matches!(self.plan, Plan::Hover(_) | Plan::Rest) && self.roll() < quick {
            (self.plan, self.left) = (Plan::Stab, 27);
        }
        // After someone it has just hit, before they are over it.
        if self.chase
            && f.action == Action::Fly
            && matches!(o.action, Action::Hurt { .. })
            && gap < 5.0
            && matches!(self.plan, Plan::Hover(_) | Plan::Swoop | Plan::Rest)
            && o.arena.over_main(o.pos)
        {
            (self.plan, self.left) = (Plan::Stab, 62);
        }
        if self.left == 0 {
            let r = self.roll();
            let rest = match self.level {
                Level::Hard => 11.0,
                Level::Normal => 20.0,
                _ => 40.0,
            };
            let bold = match self.level {
                Level::Hard => 0.95,
                Level::Normal => 0.8,
                _ => 0.7,
            };
            // A dive carries on past whoever it was meant for. Not over the edge with the leaves nearly done.
            let past = (flat(f.pos) + dir * (gap.min(5.0) + 4.0)).length();
            let risky = !f.arena.walled && past > f.arena.radius && f.lift < 55.0;
            (self.plan, self.left) = match self.plan {
                Plan::Hover(s) if risky => (Plan::Hover(s), 12),
                Plan::Swoop if gap < 2.0 && r < 0.3 => (Plan::Stab, 30),
                // Back up at once. Having to land is opening enough, except on easy.
                Plan::Swoop if self.level == Level::Easy => (Plan::Rest, 50),
                // Straight in and kick, now and then: a dive every time is easy to block.
                Plan::Hover(_) if self.level != Level::Easy && gap < 6.0 && r < 0.2 && o.arena.over_main(o.pos) => (Plan::Stab, 62),
                // Not after someone off the stage.
                Plan::Hover(_) if gap < 8.0 && r < bold && o.arena.over_main(o.pos) && o.pos.y > -0.3 => (Plan::Swoop, 54),
                Plan::Hover(_) if gap < 2.4 && r < 0.85 => (Plan::Stab, 30),
                _ => (Plan::Hover(if self.roll() < 0.5 { 1.0 } else { -1.0 }), (rest * (0.7 + r)) as u16),
            };
        }
        self.left -= 1;
        let (mut stick, mut buttons) = (Vec2::ZERO, 0);
        match self.plan {
            Plan::Swoop => {
                if self.left > 48 {
                    stick = dir;
                    buttons |= self.tap(b::SPECIAL);
                }
            }
            Plan::Rest => {
                if f.pos.y > o.pos.y.max(0.0) + 0.6 {
                    buttons |= b::DOWN;
                }
            }
            Plan::Stab => {
                stick = dir;
                if self.left > 26 {
                    // On the way in, down to where a kick lands.
                    let up = o.pos.y + 0.5 - f.pos.y;
                    if gap < 1.5 && up.abs() < 0.9 {
                        self.left = 26;
                    } else if up.abs() > 0.3 && gap < 4.0 {
                        buttons |= if up > 0.0 { b::JUMP } else { b::DOWN };
                    }
                }
                if self.left == 26 {
                    // Down onto someone below, the leaves for someone above.
                    let up = o.pos.y - f.pos.y;
                    if up > 0.7 {
                        self.last = 0;
                        return Input::new(stick, Vec2::Y, 0);
                    }
                    buttons |= if up < -1.2 { b::ATTACK | b::DOWN } else { b::ATTACK };
                }
            }
            plan => {
                let s = if let Plan::Hover(s) = plan { s } else { 1.0 };
                stick = (dir * (((gap - 4.5) * 0.5).clamp(-1.0, 1.0) + s * 0.5)).clamp_length_max(0.85);
                // Over the ground they stand on. It does not run from a jump.
                let height = o.arena.floor(o.pos) + 2.9;
                if f.pos.y < height - 0.25 {
                    buttons |= b::JUMP;
                } else if f.pos.y > height + 0.25 {
                    buttons |= b::DOWN;
                }
            }
        }
        if !f.arena.walled && f.action == Action::Fly && f.pos.y < 0.3 && (beneath(f) || edge > f.arena.radius) {
            let stick = if beneath(f) { -home } else { home };
            self.last = b::JUMP;
            return Input::new(stick, Vec2::ZERO, b::JUMP);
        }
        // Over the stage before the leaves give out.
        if edge > f.arena.radius && stick.dot(home) < 0.3 || f.lift < 34.0 && edge > f.arena.radius * 0.6 {
            stick = home;
        }
        self.last = buttons;
        Input::new(stick, Vec2::ZERO, buttons)
    }
}

/// Under the stage, or against its side.
fn beneath(f: &Fighter) -> bool {
    let hanging = matches!(f.action, Action::Ledge | Action::Climb { .. });
    !hanging && !f.arena.walled && f.pos.y < -0.3 && flat(f.pos).length() < f.arena.radius + 0.5
}

/// Where a fighter that cannot act will be in `n` frames, if nothing gets in the way.
fn ahead(f: &Fighter, n: u16) -> Vec3 {
    let s = f.stats();
    let (mut pos, mut fall, mut knock) = (f.pos, f.vel.y, f.knock);
    for _ in 0..n.saturating_sub(f.hitlag) {
        if !f.grounded {
            fall = (fall - s.heft).max(-s.fall);
        }
        let k = knock.length();
        knock *= (k - 0.051 * U).max(0.0) / k.max(1e-6);
        pos += knock + Vec3::Y * fall;
        let floor = f.arena.floor(f.pos);
        if pos.y < floor && f.arena.over_main(pos) {
            pos.y = floor;
        }
    }
    pos
}

/// When a fighter can next do something, in frames.
fn busy(f: &Fighter) -> u16 {
    let rest = match f.action {
        Action::Land { lag } => lag.saturating_sub(f.frame),
        Action::Throwing { t } => t.total().saturating_sub(f.frame),
        Action::JumpSquat { .. } => f.stats().jump_squat.saturating_sub(f.frame),
        _ => f.move_data().map_or(0, |(_, d)| {
            let end = if f.hit_groups != 0 { d.after_hit.min(d.iasa) } else { d.iasa };
            end.saturating_sub(f.frame)
        }),
    };
    rest + f.hitlag
}

impl Bot {
    /// Tumbling and close to the floor: catch the fall, or miss it.
    fn tech(&mut self, f: &Fighter, o: &Fighter) -> Option<Input> {
        let down = -(f.vel.y + f.knock.y);
        let falls = matches!(f.action, Action::Hurt { tumble: true, .. }) && !f.grounded && f.hitlag == 0;
        let high = f.pos.y - f.arena.floor(f.pos);
        if !falls || self.level == Level::Dummy || down <= 0.0 || high < 0.0 || high > down * 9.0 {
            if !falls {
                self.fall = None;
            }
            return None;
        }
        let (will, way) = match self.fall {
            Some(x) => x,
            None => {
                let sure = match self.level {
                    Level::Hard => 0.75,
                    Level::Normal => 0.4,
                    _ => 0.1,
                };
                // On the spot, or a roll to either side.
                let x = (self.roll() < sure, ((self.roll() * 3.0) as i32 - 1) as f32);
                self.fall = Some(x);
                // Let go first, so that there is something to press.
                self.last = 0;
                return x.0.then(Input::default);
            }
        };
        if !will {
            return None;
        }
        let to = flat(o.pos - f.pos).normalize_or(f.facing);
        self.last = b::SHIELD;
        Some(Input::new(to * way, Vec2::ZERO, b::SHIELD))
    }

    /// Go on with a string: whatever reaches them before they can act again. None if nothing does.
    fn string(&mut self, world: &World, f: &Fighter, o: &Fighter) -> Option<Input> {
        let Action::Hurt { frames, .. } = o.action else { return None };
        let left = frames.saturating_sub(o.frame) + o.hitlag;
        let wait = busy(f);
        let aerial = !f.grounded && f.move_data().is_some();
        if wait > 0 {
            let to = flat(ahead(o, 8) - f.pos);
            let mut buttons = 0;
            if aerial && f.vel.y < 0.0 && f.hit_groups != 0 && !f.fast_fall && o.pos.y < f.pos.y + 0.3 {
                buttons |= self.tap(b::DOWN);
            }
            self.last = buttons;
            return Some(Input::new(to.clamp_length_max(1.0), Vec2::ZERO, buttons));
        }
        // How far they will be, and how high above, when a move that starts now comes out.
        let at = |n: u16| {
            let p = ahead(o, n) - f.pos - f.vel * n as f32 * if f.grounded { 0.4 } else { 1.0 };
            (flat(p), flat(p).length(), p.y)
        };
        let ready = o.percent > 85.0;
        let (_, d5, h5) = at(5);
        let dir = flat(o.pos - f.pos).normalize_or(f.facing);
        let before = self.last;
        let mut go = |stick: Vec2, c: Vec2, buttons: u8| {
            self.last = buttons;
            Some(Input::new(stick, c, buttons))
        };
        if f.grounded {
            let (_, d8, h8) = at(8);
            if left > 8 && d8 < 1.0 && (0.3..2.3).contains(&h8) && (ready || o.percent > 40.0) {
                return go(Vec2::ZERO, Vec2::Y, 0);
            }
            if left > 7 && d8 < 1.35 && h8 < 0.5 && f.stats().can_grab && o.grab_proof == 0 {
                return go(Vec2::ZERO, Vec2::ZERO, b::GRAB);
            }
            if left > 5 && d5 < 1.1 && (0.2..1.7).contains(&h5) {
                return go(crate::world::up(world.line), Vec2::ZERO, b::ATTACK | b::TILT);
            }
            if left > 6 && d5 < 1.5 && h5 < 0.7 {
                return go(Vec2::ZERO, Vec2::ZERO, b::ATTACK | b::DOWN);
            }
            // Up after them if there is time for it.
            let (_, d, h) = at(16);
            if left > 13 && d < 2.6 && h > 0.7 {
                return go(at(12).0.clamp_length_max(1.0), Vec2::ZERO, b::JUMP);
            }
            return (left > 8).then(|| go(at(10).0.clamp_length_max(1.0), Vec2::ZERO, 0)).flatten();
        }
        let (to, d, h) = at(6);
        // Out of the air and onto the floor, while they are too fresh to be sent far.
        let catch = self.level != Level::Easy && f.stats().can_grab && !o.grounded && o.grab_proof == 0 && !ready;
        if catch && left > 8 && d < 0.9 && h.abs() < 0.5 {
            return go(Vec2::ZERO, Vec2::ZERO, b::GRAB);
        }
        if d < 0.95 && (0.5..2.1).contains(&h) {
            return go(to.clamp_length_max(1.0), Vec2::Y, 0);
        }
        if d < 1.35 && h.abs() < 0.9 {
            // Hard when it would finish them, otherwise whatever is quick.
            return if ready || d > 0.9 {
                go(dir, world.side(dir), 0)
            } else {
                go(Vec2::ZERO, Vec2::ZERO, b::ATTACK)
            };
        }
        if left > 14 && h > 1.7 && f.next_jump().is_some() && f.vel.y < 0.05 {
            return go(
                to.clamp_length_max(1.0),
                Vec2::ZERO,
                if before & b::JUMP == 0 { b::JUMP } else { 0 },
            );
        }
        let hold = if h > 1.2 && f.vel.y > 0.0 { before & b::JUMP } else { 0 };
        go((to * 1.5).clamp_length_max(1.0), Vec2::ZERO, hold)
    }

    /// What to do with the stick while frozen by a hit: lean out of the string, or toward the stage when
    /// it could be the last one. The best also see the next hit of a long move coming.
    fn endure(&mut self, f: &Fighter, dir: Vec2, home: Vec2) -> Input {
        let stick = if f.percent > 90.0 { home } else { -dir * self.lean };
        let sharp = if self.level == Level::Hard { 0.22 } else { 0.06 };
        let push = f.dragged > 0 && self.roll() < sharp;
        self.last = 0;
        // Letting go and pushing again is what counts as a push.
        let hold = if f.dragged > 0 && !push { 0.4 } else { 1.0 };
        Input::new(if self.level == Level::Easy { Vec2::ZERO } else { stick * hold }, Vec2::ZERO, 0)
    }

    fn come_back(&mut self, f: &Fighter, home: Vec2, edge: f32) -> Input {
        let (mut stick, mut buttons) = (home, 0);
        let sinking = f.vel.y + f.knock.y < 0.0;
        let out = edge > f.arena.radius - 0.4;
        match f.action {
            Action::Ledge if f.frame < 14 => stick = Vec2::ZERO,
            _ if beneath(f) => {
                // Out from under the stage, then up.
                stick = -home;
                let flies = f.action == Action::Fly;
                buttons |= if flies { b::JUMP } else { self.tap(b::JUMP) };
            }
            // Up to the height of the stage, then level until there is ground below.
            Action::Fly => {
                buttons |= if f.pos.y > 1.0 && self.last & b::DOWN == 0 {
                    b::JUMP | b::DOWN
                } else {
                    b::JUMP
                }
            }
            Action::Air | Action::Hurt { .. } if out && sinking && f.pos.y < 0.4 => {
                // Without wings, drift in as far as it goes before spending anything.
                let flies = f.kind == Kind::Third;
                if f.next_jump().is_some() && (flies || f.pos.y < -0.4) {
                    buttons |= self.tap(b::JUMP);
                } else if f.kind == Kind::Third && f.energy > 10.0 {
                    // With no jumps left, a fresh press flies at once.
                    buttons |= self.tap(b::JUMP);
                } else if f.pos.y < -1.8 && f.next_jump().is_none() && move_data(f.kind, Move::Rise).is_some_and(|d| d.energy < f.energy) {
                    buttons |= b::JUMP | self.tap(b::SPECIAL);
                }
            }
            _ => {}
        }
        self.last = buttons;
        Input::new(stick, Vec2::ZERO, buttons)
    }
}

impl Policy for Bot {
    fn act(&mut self, world: &World, me: usize) -> Input {
        let (f, o) = (&world.fighters[me], &world.fighters[1 - me]);
        if self.level == Level::Dummy && f.grounded {
            return Input::default();
        }
        if o.strung != self.string {
            // Once for each hit: see it through, or not.
            self.string = o.strung;
            let will = match self.level {
                Level::Hard => 0.85,
                Level::Normal => 0.5,
                _ => 0.12,
            };
            self.chase = o.strung > 0 && self.roll() < will;
            self.lean = if self.roll() < 0.7 { 1.0 } else { -1.0 };
        }
        if let Some(i) = self.tech(f, o) {
            return i;
        }
        if f.kind == Kind::Flyer {
            if self.level == Level::Dummy {
                return Input::default();
            }
            if !f.spent {
                return self.fly(world, me);
            }
            if matches!(self.plan, Plan::Hover(_) | Plan::Swoop | Plan::Rest) {
                self.left = 0; // on foot now
            }
        }
        let to = flat(o.pos - f.pos);
        let dir = to.normalize_or(f.facing);
        let home = -flat(f.pos).normalize_or(Vec2::X);
        let edge = flat(f.pos).length();
        let (mut stick, mut buttons) = (Vec2::ZERO, 0u8);

        // Off the stage, or about to be: nothing matters except getting back.
        let soon = flat(f.pos + (f.vel + f.knock) * 10.0).length();
        if !f.arena.walled && !f.grounded && (edge.max(soon) > f.arena.radius - 0.4 || beneath(f)) {
            return self.come_back(f, home, edge);
        }

        if matches!(f.action, Action::Hurt { .. }) && f.hitlag > 0 {
            return self.endure(f, dir, home);
        }
        let able = !f.helpless()
            && !matches!(
                f.action,
                Action::Holding { .. } | Action::Down | Action::GetUp { .. } | Action::Tech { .. } | Action::Ledge
            );
        if self.chase
            && able
            && let Some(i) = self.string(world, f, o)
        {
            return i;
        }

        // Being drawn in: run while it is far, and up close hit whoever does it.
        if let Some(mouth) = ball::mouth(o)
            && able
            && !f.intangible()
            && to.dot(o.facing) < 0.0
            && (mouth - f.centre()).length() < ball::DRAWS
        {
            let awake = match self.level {
                Level::Hard => 14,
                Level::Normal => 24,
                _ => 60,
            };
            if o.charge > awake {
                let close = to.length() < 1.9;
                let hit = if close { self.tap(b::ATTACK) } else { 0 };
                self.last = hit;
                return Input::new(if close { Vec2::ZERO } else { -dir }, Vec2::ZERO, hit);
            }
        }
        match f.action {
            // Over the edge if it is near, else up, to go after them.
            Action::Throwing { t } if t.warps() => {
                let near = f.arena.radius - edge < 5.0 || o.percent > 80.0;
                self.last = 0;
                return Input::new(if near { -home } else { Vec2::ZERO }, if near { Vec2::ZERO } else { Vec2::Y }, 0);
            }
            Action::Respawn if f.frame > 60 => stick = dir,
            Action::Down if f.frame > 20 => stick = home,
            Action::Held | Action::Dizzy => {
                if world.time.is_multiple_of(7) && self.roll() < 0.6 {
                    buttons |= self.tap(b::ATTACK);
                }
            }
            Action::Holding { .. } => {
                if !f.grounded {
                    // Off the stage or nearly: away with them. Otherwise down, and after them.
                    self.last = 0;
                    let out = f.arena.radius - flat(f.pos).length() < 3.0;
                    let away = if out { (-home, Vec2::ZERO) } else { (Vec2::ZERO, Vec2::NEG_Y) };
                    return if f.frame > 8 {
                        Input::new(away.0, away.1, 0)
                    } else {
                        Input::default()
                    };
                }
                // Down leads on while they are fresh, up a little later.
                if f.frame > 10 && self.chase && o.percent < 60.0 {
                    self.last = b::DOWN;
                    return Input::new(Vec2::ZERO, Vec2::NEG_Y, 0);
                }
                if f.frame > 10 && self.chase && o.percent < 100.0 {
                    self.last = 0;
                    return Input::new(Vec2::ZERO, Vec2::Y, 0);
                }
                if f.frame > 18 {
                    // Throw toward the nearest edge.
                    stick = if home.dot(f.facing) > 0.0 { -f.facing } else { f.facing };
                }
            }
            _ => {
                // React to an attack that is on its way, some of the time.
                let threat = matches!(o.action, Action::Attack { .. }) && o.frame == 4 && to.length() < 2.6;
                let sharp = match self.level {
                    Level::Hard => 0.6,
                    Level::Normal => 0.28,
                    _ => 0.08,
                };
                let dive =
                    o.kind == Kind::Flyer && matches!(o.action, Action::Attack { m: Move::Rush, .. }) && o.frame == 15 && to.length() < 9.0;
                if dive && self.roll() < sharp * 0.5 + 0.1 {
                    (self.plan, self.left) = (Plan::Block, 24);
                } else if threat && self.roll() < sharp {
                    // He steps out of nowhere as well, and the robots do not.
                    (self.plan, self.left) = if self.roll() < if f.kind == Kind::Third { 0.3 } else { 0.4 } {
                        (Plan::Step, 14)
                    } else {
                        (Plan::Block, 22)
                    };
                } else if o.action == Action::Grab && o.frame == 2 && self.roll() < sharp {
                    (self.plan, self.left) = (Plan::Dodge, 6);
                }
                if self.left == 0 {
                    self.choose(world, me);
                }
                self.left = self.left.saturating_sub(1);
                // Too charged is as bad as empty.
                if f.uses_energy() && f.energy > 80.0 {
                    buttons |= b::DOWN | self.tap(b::SPECIAL);
                } else {
                    match self.plan {
                        Plan::Wait | Plan::Hover(_) | Plan::Swoop | Plan::Rest => {}
                        Plan::Approach => stick = if to.length() > 1.5 { dir } else { Vec2::ZERO },
                        Plan::Sway => stick = if (self.left / 9).is_multiple_of(2) { dir } else { -dir },
                        Plan::Step => {
                            // Back, and in again behind whatever missed.
                            stick = if self.left > 5 { -dir } else { dir };
                            if self.left == 0 {
                                (self.plan, self.left) = (Plan::Stab, 14);
                            }
                        }
                        Plan::Retreat => stick = (home * 0.6 - dir).normalize_or(home),
                        Plan::Stab => {
                            // Up to them first. Swinging at the air helps nobody.
                            let up = o.pos.y - f.pos.y;
                            if to.length() > 1.45 {
                                stick = dir;
                            }
                            if to.length() < 1.9 && up.abs() < 1.3 && !o.intangible() {
                                if f.can_dash_attack() && f.facing.dot(dir) > 0.0 {
                                    stick = Vec2::ZERO;
                                }
                                buttons |= self.tap(b::ATTACK);
                            } else if up > 1.3 && to.length() < 1.6 && self.last & b::ATTACK == 0 {
                                // Straight up at someone overhead.
                                self.last = b::ATTACK;
                                return Input::new(crate::world::up(world.line), Vec2::ZERO, b::ATTACK | b::TILT);
                            }
                        }
                        Plan::Heavy => {
                            if to.length() > 1.7 && self.left > 2 && self.left <= 18 {
                                stick = dir;
                                self.left = 19; // not until it would reach
                                self.wait += 1;
                                if self.wait > 24 {
                                    (self.wait, self.left) = (0, 0);
                                }
                            } else if self.left <= 18 && self.left > 2 {
                                (self.wait, self.left) = (0, 2);
                                let i = Input::new(Vec2::ZERO, world.side(dir), 0);
                                self.last = 0;
                                return i;
                            }
                        }
                        Plan::Grab => {
                            if self.left == 12 && f.grounded {
                                buttons |= b::GRAB;
                            }
                        }
                        Plan::Block => {
                            // The best let go just as it lands, now and then.
                            let lands = o
                                .move_data()
                                .and_then(|(_, d)| d.hits.first().map(|h| h.frames.0.saturating_sub(o.frame)));
                            let parry = self.level == Level::Hard && self.seed.is_multiple_of(4) && f.frame > 3;
                            if !(parry && f.action == Action::Shield && lands.is_some_and(|n| (1..=3).contains(&n))) {
                                buttons |= b::SHIELD;
                            }
                            // And hold on to whoever hit the shield.
                            let near = to.length() < 1.5 && self.level != Level::Easy;
                            if near && f.stats().can_grab && matches!(f.action, Action::ShieldStun { .. }) {
                                buttons |= self.tap(b::GRAB);
                            }
                        }
                        Plan::Dodge => {
                            buttons |= b::SHIELD;
                            if self.left < 5 {
                                buttons |= b::DOWN;
                            }
                        }
                        Plan::Leap => {
                            stick = dir;
                            if self.left > 26 {
                                buttons |= b::JUMP;
                            } else if self.left < 18 && to.length() < 2.4 {
                                buttons |= self.tap(b::ATTACK);
                            }
                        }
                        Plan::Hunt => {
                            let up = o.pos.y - f.pos.y;
                            stick = (to * 1.2).clamp_length_max(1.0);
                            let rise = f.uses_energy() && f.energy > 30.0 && self.left.is_multiple_of(8);
                            if rise && to.length() < 1.4 && (0.2..2.4).contains(&up) && self.roll() < 0.4 {
                                self.last = b::JUMP | b::SPECIAL;
                                return Input::new(stick, Vec2::ZERO, self.last);
                            }
                            if f.grounded {
                                buttons |= b::JUMP;
                                if to.length() > 2.6 {
                                    buttons = 0;
                                }
                            } else if to.length() < 1.3 && (-0.6..2.4).contains(&up) {
                                // Whatever points at it.
                                let c = if up > 0.8 { Vec2::Y } else { Vec2::ZERO };
                                let hit = if up > 0.8 { 0 } else { self.tap(b::ATTACK) };
                                self.last = hit;
                                return Input::new(stick, c, hit);
                            } else if up > 1.6 {
                                let double = f.vel.y < 0.0 && f.next_jump().is_some();
                                buttons |= if double { self.tap(b::JUMP) } else { self.last & b::JUMP };
                            }
                        }
                        Plan::Shoot => {
                            if self.left == 26 {
                                buttons |= b::SPECIAL;
                            }
                        }
                        Plan::Swallow => {
                            if self.left > 52 {
                                stick = dir * 0.4;
                            } else {
                                buttons |= b::SPECIAL;
                                let gone = to.length() > 4.4 || to.dot(f.facing) < 0.0 || o.pos.y - f.pos.y > 2.2;
                                if gone && f.charge > 0 {
                                    self.left = 0;
                                }
                            }
                        }
                        Plan::Roll(wound) => {
                            stick = if wound { Vec2::ZERO } else { dir };
                            if self.left == 26 || wound && (14..26).contains(&self.left) {
                                buttons |= b::SPECIAL;
                            }
                            if wound && self.left >= 14 {
                                buttons |= b::DOWN;
                            }
                        }
                        Plan::Fly => {
                            let (up, gap) = (o.pos.y - f.pos.y, to.length());
                            stick = (to * 0.8).clamp_length_max(1.0);
                            if f.energy < 26.0 {
                                self.left = 0; // enough left to get home on
                            } else if f.action != Action::Fly {
                                buttons |= b::JUMP;
                            } else {
                                // Level with them, or on the way there.
                                let high = if o.grounded { up + 1.0 } else { up };
                                buttons |= match high {
                                    h if h > 0.25 => b::JUMP,
                                    h if h < -0.6 => b::JUMP | b::DOWN,
                                    _ => 0,
                                };
                                let swing = self.last & b::ATTACK == 0 && f.frame > 5;
                                if swing && gap < 1.4 && (0.9..2.4).contains(&up) {
                                    self.last = 0;
                                    return Input::new(stick, Vec2::Y, 0);
                                } else if swing && gap < 1.0 && (-3.5..-1.2).contains(&up) && edge < f.arena.radius - 1.0 {
                                    buttons |= b::DOWN | b::ATTACK;
                                } else if swing && gap < 1.3 && up.abs() < 1.0 {
                                    stick = Vec2::ZERO;
                                    buttons |= b::ATTACK;
                                } else if swing && gap < 3.4 && up.abs() < 1.6 {
                                    stick = dir;
                                    buttons |= b::ATTACK;
                                }
                            }
                        }
                    }
                }
                // Do not walk off by accident.
                if f.grounded
                    && !f.arena.walled
                    && f.pos.y < 0.5
                    && soon > f.arena.radius - 1.6
                    && stick.length() > 0.1
                    && stick.normalize().dot(home) < 0.35
                {
                    // A dash would slide off it.
                    stick = if edge > f.arena.radius - 1.6 { home } else { Vec2::ZERO };
                }
            }
        }
        // Nobody turns by himself, so face them before doing anything, or in the same moment.
        let free = buttons & (b::SHIELD | b::DOWN | b::JUMP) == 0;
        if f.grounded && stick == Vec2::ZERO && f.facing.dot(dir) < 0.0 && free {
            stick = dir * if buttons == 0 { 0.2 } else { 0.4 };
        }
        self.last = buttons;
        Input::new(stick, Vec2::ZERO, buttons)
    }
}
