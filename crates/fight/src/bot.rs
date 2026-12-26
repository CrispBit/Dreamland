//! A simple scripted opponent. A trained agent only has to implement [`Policy`] to replace it.

use crate::data::move_data;
use crate::fighter::{Action, Fighter, flat};
use crate::{Input, Kind, Move, World, button as b};
use glam::Vec2;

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
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plan {
    Wait,
    Approach,
    Circle(f32),
    Retreat,
    Stab,
    Heavy,
    Grab,
    Block,
    Dodge,
    Leap,
    Shoot,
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
        let pace = match self.level {
            Level::Hard => 0.45,
            Level::Normal => 1.0,
            _ => 1.9,
        };
        let flier = f.kind == Kind::Third;
        let above = o.pos.y - f.pos.y > 0.9 && !o.grounded;
        let eager = match self.level {
            Level::Hard => 0.75,
            Level::Normal => 0.6,
            _ => 0.8,
        };
        (self.plan, self.left) = if flier && above && gap < 8.0 && f.energy > 35.0 && r < eager {
            (Plan::Fly, 100)
        } else if above && gap < 5.0 && r < eager {
            (Plan::Hunt, 40)
        } else if above && gap < 5.0 {
            // Keep moving under it, or wait behind a shield.
            let side = if self.roll() < 0.5 { 1.0 } else { -1.0 };
            (if self.roll() < 0.3 { Plan::Block } else { Plan::Circle(side) }, 20)
        } else if gap > 6.0 {
            match r {
                r if flier && r < 0.3 && f.energy > 40.0 => (Plan::Shoot, 30),
                r if flier && r < 0.45 && f.energy > 45.0 => (Plan::Fly, 60),
                r if r < 0.85 => (Plan::Approach, 24),
                _ => (Plan::Wait, 14),
            }
        } else if gap > 2.1 {
            match r {
                r if r < 0.45 => (Plan::Approach, 14),
                r if r < 0.65 => (Plan::Circle(if self.roll() < 0.5 { 1.0 } else { -1.0 }), 26),
                r if r < 0.78 => (Plan::Leap, 34),
                r if r < 0.9 => (Plan::Heavy, 20),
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
                r if r < 0.82 => (Plan::Block, 26),
                _ => (Plan::Retreat, 18),
            }
        };
        if matches!(self.plan, Plan::Wait | Plan::Circle(_) | Plan::Retreat) {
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
            Level::Hard => 0.65,
            Level::Normal => 0.4,
            _ => 0.05,
        };
        if threat && f.action == Action::Fly && f.lift > 15.0 && edge < f.arena.radius - 2.0 && self.roll() < sharp {
            self.last = b::SHIELD | b::JUMP;
            return Input::new(if edge > 5.0 { home } else { -dir }, Vec2::ZERO, self.last);
        }
        // Someone has come up to it: fight back.
        let close = to.length() < 2.1 && (o.pos.y - f.pos.y).abs() < 1.8 && !o.intangible();
        let quick = match self.level {
            Level::Hard => 0.22,
            Level::Normal => 0.16,
            _ => 0.03,
        };
        if close && f.action == Action::Fly && matches!(self.plan, Plan::Hover(_) | Plan::Rest) && self.roll() < quick {
            (self.plan, self.left) = (Plan::Stab, 27);
        }
        if self.left == 0 {
            let r = self.roll();
            let rest = match self.level {
                Level::Hard => 16.0,
                Level::Normal => 26.0,
                _ => 24.0,
            };
            let bold = match self.level {
                Level::Hard => 0.88,
                Level::Normal => 0.78,
                _ => 0.9,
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
                let around = Vec2::new(-dir.y, dir.x) * s;
                stick = (around * 0.7 + dir * ((gap - 4.5) * 0.5).clamp(-1.0, 1.0)).clamp_length_max(0.85);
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

impl Bot {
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
                if f.air_jumps > 0 && (flies || f.pos.y < -0.4) {
                    buttons |= self.tap(b::JUMP);
                } else if f.kind == Kind::Third && f.energy > 10.0 {
                    // With no jumps left, a fresh press flies at once.
                    buttons |= self.tap(b::JUMP);
                } else if f.pos.y < -1.8 && f.air_jumps == 0 && move_data(f.kind, Move::Rise).is_some_and(|d| d.energy < f.energy) {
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

        match f.action {
            Action::Respawn if f.frame > 60 => stick = dir,
            Action::Down if f.frame > 20 => stick = home,
            Action::Held | Action::Dizzy => {
                if world.time.is_multiple_of(7) && self.roll() < 0.6 {
                    buttons |= self.tap(b::ATTACK);
                }
            }
            Action::Holding { .. } => {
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
                    (self.plan, self.left) = (Plan::Block, 22);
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
                        Plan::Circle(s) => stick = Vec2::new(-dir.y, dir.x) * s * 0.7,
                        Plan::Retreat => stick = (home * 0.6 - dir).normalize_or(home),
                        Plan::Stab => {
                            // Up to them first. Swinging at the air helps nobody.
                            let up = o.pos.y - f.pos.y;
                            if to.length() > 1.45 {
                                stick = dir;
                            }
                            if to.length() < 1.9 && up.abs() < 1.3 && !o.intangible() {
                                buttons |= self.tap(b::ATTACK);
                            } else if up > 1.3 && to.length() < 1.6 && self.last & b::ATTACK == 0 {
                                // Straight up at someone overhead.
                                self.last = b::ATTACK;
                                return Input::new(Vec2::ZERO, Vec2::Y * 0.5, b::ATTACK);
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
                                let i = Input::new(Vec2::ZERO, Vec2::new(1.0, 0.0), 0);
                                self.last = 0;
                                return i;
                            }
                        }
                        Plan::Grab => {
                            if self.left == 12 {
                                buttons |= b::GRAB;
                            }
                        }
                        Plan::Block => buttons |= b::SHIELD,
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
                                let double = f.vel.y < 0.0 && f.air_jumps > 0;
                                buttons |= if double { self.tap(b::JUMP) } else { self.last & b::JUMP };
                            }
                        }
                        Plan::Shoot => {
                            if self.left == 26 {
                                buttons |= b::SPECIAL;
                            }
                        }
                        Plan::Fly => {
                            let (up, gap) = (o.pos.y - f.pos.y, to.length());
                            stick = (to * 0.8).clamp_length_max(1.0);
                            if f.energy < 18.0 {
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
                    // Along the rim counts too: a dash would slide off it.
                    stick = home * 0.6;
                }
            }
        }
        self.last = buttons;
        Input::new(stick, Vec2::ZERO, buttons)
    }
}
