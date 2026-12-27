//! What training teaches. A lesson is a list of steps, and a step knows when it has been done and how
//! to do it: `show` presses the same keys a person would. A test plays every lesson that way, so
//! none can ask for something that does not work.

use crate::binds::Act;
use crate::controls::{Held, seen};
use bevy::math::{Vec2, Vec3};
use dreamland_fight::data::Throw;
use dreamland_fight::fighter::{Cue, flat};
use dreamland_fight::{Action, Arena, Event, Fighter, Input, Kind, Move, World, button as b};

/// What the opponent does meanwhile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Foe {
    Still,
    /// Walks up and winds up a smash, over and over.
    Smashes,
    /// Jumps on the spot.
    Hops,
    /// Rises on lightning through you, over and over: a move of three hits.
    Rises,
}

/// A step's own notes, blank again for each step.
#[derive(Clone, Copy, Default)]
pub struct Memo {
    pub t: u32,
    n: u32,
    flag: bool,
    v: f32,
    way: Vec3,
}

/// Everything a step can look at.
pub struct Look<'a> {
    pub w: &'a World,
    /// The stick as it is on screen: up is away from the camera.
    pub stick: Vec2,
    /// The way the camera looks.
    pub forward: Vec2,
}

pub struct Step {
    pub name: &'static str,
    /// What to press, in symbols. See [`symbols`].
    pub keys: &'static str,
    /// The stick should point here, in degrees from the right.
    pub aim: Option<f32>,
    done: fn(&Look, &mut Memo) -> bool,
    show: fn(&Look, &Memo) -> Held,
}

/// One thing in a row of symbols. As text: an [`Act`] by its name, `any`, `to` and `away` for the stick,
/// `atmark`, `atfoe`, `ataway`, `atup` and `atdown` for where the mouse should be, `+` for together, `>` for after that, a word in capitals for the moment, and `x3`. `_` means hold it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Symbol {
    Press(Act, bool),
    Stick(Way, bool),
    /// The mouse, pointed: at the mark, if it is any way.
    Point(Way),
    And,
    Then,
    When(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Any,
    /// Toward the opponent.
    To,
    Away,
    Up,
    Down,
}

pub fn symbols(text: &'static str) -> impl Iterator<Item = Symbol> {
    text.split(' ').map(|w| {
        let (name, held) = w.strip_suffix('_').map_or((w, false), |n| (n, true));
        match name {
            "+" => Symbol::And,
            ">" => Symbol::Then,
            "any" => Symbol::Stick(Way::Any, held),
            "to" => Symbol::Stick(Way::To, held),
            "away" => Symbol::Stick(Way::Away, held),
            "atmark" => Symbol::Point(Way::Any),
            "ataway" => Symbol::Point(Way::Away),
            "atfoe" => Symbol::Point(Way::To),
            "atup" => Symbol::Point(Way::Up),
            "atdown" => Symbol::Point(Way::Down),
            _ => match Act::ALL.into_iter().find(|a| format!("{a:?}") == name) {
                Some(a) => Symbol::Press(a, held),
                None => Symbol::When(name),
            },
        }
    })
}

pub struct Lesson {
    pub name: &'static str,
    pub about: &'static str,
    pub foe: Foe,
    pub kind: Kind,
    /// Damage you and the opponent have, whenever there is a quiet moment.
    pub percent: [f32; 2],
    /// How far apart you start.
    gap: f32,
    /// All in one string: if the opponent gets away, it starts over.
    pub string: bool,
    /// Over so soon that it is shown in slow motion.
    pub slow: bool,
    /// For the mouse and the keyboard: the mouse aims.
    mouse: bool,
    pub steps: Vec<Step>,
}

impl Look<'_> {
    fn me(&self) -> &Fighter {
        &self.w.fighters[0]
    }

    fn foe(&self) -> &Fighter {
        &self.w.fighters[1]
    }

    fn to(&self) -> Vec2 {
        flat(self.foe().pos - self.me().pos)
    }

    fn cue(&self, want: impl Fn(&Cue) -> bool) -> bool {
        self.w
            .events
            .iter()
            .any(|e| matches!(e, Event::Fighter { who: 0, cue } if want(cue)))
    }

    fn swing(&self, m: Move) -> bool {
        self.cue(|c| *c == Cue::Swing(m))
    }

    /// You hit with this just now.
    fn hit(&self, m: Move) -> bool {
        self.w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. }))
            && matches!(self.me().action, Action::Attack { m: now, .. } if now == m)
    }

    fn threw(&self, t: Throw) -> bool {
        self.w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. })) && self.me().action == Action::Throwing { t }
    }

    /// The hit you took just now, and the way it launches.
    fn taken(&self) -> Option<Vec3> {
        self.w.events.iter().find_map(|e| match e {
            Event::Hit { who: 0, away, .. } => Some(*away),
            _ => None,
        })
    }

    // --- for showing how ---

    /// The keys that come closest to going that way on the ground.
    fn go(&self, way: Vec2) -> Held {
        let f = self.forward;
        let way = way.normalize_or_zero();
        let (x, y) = (way.dot(Vec2::new(-f.y, f.x)), way.dot(f));
        let mut h = Held::default();
        // On the ground it is one or the other.
        let (x, y) = match self.me().grounded {
            true if x.abs() >= y.abs() => (x, 0.0),
            true => (0.0, y),
            false => (x, y),
        };
        for (on, a) in [
            (x > 0.38, Act::Right),
            (x < -0.38, Act::Left),
            (y > 0.38, Act::Up),
            (y < -0.38, Act::Down),
        ] {
            if on {
                h = h.with(a);
            }
        }
        h
    }

    /// The smash to the side the opponent is on.
    fn smash(&self) -> Held {
        let left = seen(self.to(), self.forward).x < 0.0;
        Held::of(&[if left { Act::SmashLeft } else { Act::SmashRight }])
    }

    /// A press that is let go again by itself.
    fn tap(&self, a: Act) -> Held {
        let bit = match a {
            Act::Attack | Act::Upward => b::ATTACK,
            Act::Special => b::SPECIAL,
            Act::Jump => b::JUMP,
            Act::Shield => b::SHIELD,
            Act::Grab => b::GRAB,
            _ => b::DOWN,
        };
        if self.me().input.held(bit) { NONE } else { Held::of(&[a]) }
    }

    fn free(&self) -> bool {
        matches!(self.me().action, Action::Idle | Action::Walk | Action::Crouch)
    }

    /// Up to the opponent at a walk, then `then`.
    fn up_to(&self, gap: f32, then: Held) -> Held {
        if self.to().length() > gap && self.me().grounded {
            self.go(self.to()).with(Act::Walk)
        } else {
            then
        }
    }

    /// Jump next to the opponent and do something on the way up.
    fn leap(&self, then: Held) -> Held {
        let f = self.me();
        if f.grounded {
            self.up_to(1.5, if self.free() { self.tap(Act::Jump) } else { NONE })
        } else if f.action == Action::Air && f.frame > 2 {
            then
        } else {
            NONE
        }
    }

    /// Get into the air and stay there, then `then`.
    fn fly(&self, then: Held) -> Held {
        let f = self.me();
        match f.action {
            Action::Fly if f.pos.y < 1.6 => Held::of(&[Act::Jump]),
            Action::Fly => then,
            Action::Idle | Action::Walk if f.input.held(b::JUMP) => NONE,
            Action::Attack { .. } | Action::Land { .. } => NONE,
            _ => Held::of(&[Act::Jump]),
        }
    }

    /// Take hold, then `then`.
    fn hold(&self, then: Held) -> Held {
        match self.me().action {
            Action::Holding { .. } if self.me().frame > 8 => then,
            Action::Holding { .. } | Action::Throwing { .. } => NONE,
            _ if self.foe().grounded => self.up_to(1.2, self.tap(Act::Grab)),
            _ => NONE,
        }
    }
}

const NONE: Held = Held(0);

fn keys(all: &[Act]) -> Held {
    Held::of(all)
}

/// `n` ticks in a row.
fn lasts(m: &mut Memo, now: bool, n: u32) -> bool {
    m.n = if now { m.n + 1 } else { 0 };
    m.n >= n
}

/// Whether a jump just ended, and how high it went.
fn landed(l: &Look, m: &mut Memo) -> Option<f32> {
    if l.cue(|c| *c == Cue::Jump) {
        m.v = 0.0;
        m.flag = false;
    }
    m.flag |= l.cue(|c| *c == Cue::FastFall);
    m.v = m.v.max(l.me().pos.y);
    l.cue(|c| *c == Cue::Land).then_some(m.v)
}

fn step(name: &'static str, keys: &'static str, done: fn(&Look, &mut Memo) -> bool, show: fn(&Look, &Memo) -> Held) -> Step {
    Step {
        name,
        keys,
        aim: None,
        done,
        show,
    }
}

/// Back and forth on the line, well inside the stage.
fn round(l: &Look) -> Vec2 {
    let to = l.to().normalize_or(Vec2::X);
    let p = flat(l.me().pos);
    // Where there is more room, and never into the opponent.
    let away = p.dot(-to) < 8.0 && (l.to().length() < 3.0 || l.me().facing.dot(to) < 0.0);
    if away { -to } else { to }
}

/// Round the opponent, whichever way keeps to the stage.
fn aside(l: &Look) -> Held {
    keys(&[if flat(l.me().pos).dot(l.forward) > 0.0 {
        Act::Down
    } else {
        Act::Up
    }])
}

/// Under the nearest platform and up through it.
fn climb(l: &Look) -> Held {
    let f = l.me();
    let to = platform(l).map_or(Vec2::ZERO, |p| flat(p - f.pos));
    match f.action {
        _ if to.length() > 1.0 => l.go(to),
        Action::JumpSquat { .. } => keys(&[Act::Jump]),
        _ if f.pos.y < 2.5 && (l.free() || f.action == Action::Skid) => l.tap(Act::Jump),
        _ => NONE,
    }
}

/// Over the edge and back to it.
fn overboard(l: &Look) -> Held {
    let out = flat(l.me().pos).normalize_or(Vec2::X);
    if l.me().grounded { l.go(out).with(Act::Walk) } else { l.go(-out) }
}

/// The nearest platform.
fn platform(l: &Look) -> Option<Vec3> {
    let p = l.me().pos;
    let at = l.me().arena.platforms.iter().map(|d| d.at);
    at.min_by(|a, b| flat(*a - p).length().total_cmp(&flat(*b - p).length()))
}

fn winding(l: &Look) -> Option<u16> {
    matches!(l.foe().action, Action::Attack { .. }).then_some(l.foe().frame)
}

fn blocked(l: &Look, well: bool) -> bool {
    l.w.events
        .iter()
        .any(|e| matches!(e, Event::Block { who: 0, perfect, .. } if *perfect || !well))
}

fn lesson(name: &'static str, about: &'static str, steps: Vec<Step>) -> Lesson {
    Lesson {
        name,
        about,
        foe: Foe::Still,
        kind: Kind::Robot,
        percent: [0.0, 20.0],
        gap: 4.0,
        string: false,
        slow: false,
        mouse: false,
        steps,
    }
}

/// The lessons for a keyboard alone, or for one with a mouse. Most are the same, but for the keys.
pub fn all(alone: bool) -> Vec<Lesson> {
    let mut all = every();
    all.retain(|l| !alone || l.name != "Aiming");
    if !alone {
        for l in &mut all {
            l.mouse = true;
            for s in &mut l.steps {
                s.keys = match s.keys {
                    "SmashRight" => "atfoe + Smash",
                    "SmashRight_" => "atfoe + Smash_",
                    "AIR away_ + Attack" => "AIR any_ + ataway + Attack",
                    "Grab > away" => "Grab > any + ataway",
                    k => k,
                };
            }
        }
    }
    all
}

fn every() -> Vec<Lesson> {
    vec![
        lesson(
            "Running and walking",
            "All the way runs, part of the way walks. A stick does both. Keys need one more for a walk.",
            vec![
                step(
                    "Run",
                    "any_",
                    |l, m| lasts(m, l.me().action == Action::Run, 20),
                    |l, _| l.go(round(l)),
                ),
                step(
                    "Walk",
                    "Walk_ + any_",
                    |l, m| lasts(m, l.me().action == Action::Walk && l.stick.length() > 0.45, 30),
                    |l, _| if l.free() { l.go(round(l)).with(Act::Walk) } else { NONE },
                ),
                step(
                    "Turn round",
                    "to_ > away_",
                    |l, _| matches!(l.me().action, Action::RunTurn { .. }),
                    |l, m| l.go(if m.t % 80 < 45 { round(l) } else { -round(l) }),
                ),
                step(
                    "Shield stop",
                    "any_ > Shield_",
                    |l, m| {
                        m.flag |= l.cue(|c| *c == Cue::Brake);
                        m.flag &= l.me().action == Action::Shield;
                        m.flag && flat(l.me().vel).length() < 0.005
                    },
                    |l, m| {
                        if m.t % 80 < 30 {
                            l.go(round(l))
                        } else if m.t % 80 < 50 {
                            keys(&[Act::Shield])
                        } else {
                            NONE
                        }
                    },
                ),
            ],
        ),
        Lesson {
            foe: Foe::Smashes,
            gap: 3.0,
            ..lesson(
                "Sidestep",
                "Up and down go round them: a tap is a quick step, holding walks on. What goes straight misses you.",
                vec![
                    step(
                        "Step round",
                        "Up",
                        |l, _| l.cue(|c| *c == Cue::Sidestep),
                        |l, m| if l.free() && m.t % 40 > 20 { aside(l) } else { NONE },
                    ),
                    step(
                        "Walk round",
                        "Up_",
                        |l, m| lasts(m, matches!(l.me().action, Action::Circle { .. }), 35),
                        |_, m| if m.t % 200 < 100 { keys(&[Act::Up]) } else { keys(&[Act::Down]) },
                    ),
                    step(
                        "Past a smash",
                        "HIT Up",
                        |l, m| {
                            m.flag |= l.cue(|c| *c == Cue::Sidestep) && winding(l).is_some();
                            m.flag &= l.taken().is_none();
                            m.flag && winding(l).is_some_and(|f| f > 30)
                        },
                        |l, _| {
                            if winding(l).is_some_and(|f| (12..18).contains(&f)) {
                                aside(l)
                            } else {
                                NONE
                            }
                        },
                    ),
                    step(
                        "And hit back",
                        "HIT Up > to_ + Attack",
                        |l, m| {
                            m.n = if l.cue(|c| *c == Cue::Sidestep) && winding(l).is_some() {
                                70
                            } else {
                                m.n.saturating_sub(1)
                            };
                            m.n *= u32::from(l.taken().is_none());
                            m.n > 0 && l.w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. }))
                        },
                        |l, _| match winding(l) {
                            Some(f) if (12..18).contains(&f) => aside(l),
                            // In with a dash, and hit out of it.
                            _ if l.me().action == Action::Dash && l.to().length() < 2.2 => l.go(l.to()).and(l.tap(Act::Attack)),
                            Some(f) if f > 18 && !matches!(l.me().action, Action::Attack { .. }) => l.go(l.to()),
                            _ => NONE,
                        },
                    ),
                ],
            )
        },
        Lesson {
            gap: 1.4,
            ..lesson(
                "Aiming",
                "Hold any direction and point: over you for what goes up, under you for what goes low. A smash always goes there.",
                vec![
                    step(
                        "Up",
                        "any_ + atup + Attack",
                        |l, _| l.swing(Move::UpTilt),
                        |l, _| {
                            if l.free() {
                                l.go(l.to()).with(Act::Walk).and(l.tap(Act::Attack))
                            } else {
                                NONE
                            }
                        },
                    ),
                    step(
                        "Low",
                        "any_ + atdown + Attack",
                        |l, _| l.swing(Move::DownTilt),
                        |l, _| {
                            if l.free() {
                                l.go(l.to()).with(Act::Walk).and(l.tap(Act::Attack))
                            } else {
                                NONE
                            }
                        },
                    ),
                    step(
                        "Rush back",
                        "any_ + ataway + Special",
                        |l, _| l.swing(Move::Rush) && l.me().facing.dot(l.to()) < 0.0,
                        |l, _| {
                            if l.free() {
                                l.go(l.to()).with(Act::Walk).and(l.tap(Act::Special))
                            } else {
                                NONE
                            }
                        },
                    ),
                    Step {
                        aim: Some(60.0),
                        ..step(
                            "Rise at the mark",
                            "any_ + atmark + Special",
                            |l, _| {
                                let f = l.me();
                                let right = Vec2::new(-l.forward.y, l.forward.x);
                                matches!(f.action, Action::Attack { m: Move::Rise, .. }) && f.frame == 17 && flat(f.vel).dot(right) > 0.02
                            },
                            |l, _| match l.me().action {
                                Action::Attack { m: Move::Rise, .. } => keys(&[Act::Right]),
                                Action::JumpSquat { .. } => keys(&[Act::Right, Act::Special]),
                                _ if l.free() && flat(l.me().pos).length() > 5.0 => l.go(-flat(l.me().pos)),
                                _ if l.free() => keys(&[Act::Right]).and(l.tap(Act::Special)),
                                _ => NONE,
                            },
                        )
                    },
                    step(
                        "Smash",
                        "atfoe + Smash",
                        |l, _| l.hit(Move::ForwardSmash),
                        |l, _| l.up_to(1.4, if l.free() { keys(&[Act::Smash]) } else { NONE }),
                    ),
                ],
            )
        },
        lesson(
            "Jumping",
            "How long you press decides how high you go. Down past the top drops you fast.",
            vec![
                step(
                    "Short hop",
                    "Jump",
                    |l, m| landed(l, m).is_some_and(|h| h < 1.8),
                    |l, _| if l.free() { l.tap(Act::Jump) } else { NONE },
                ),
                step(
                    "Full hop",
                    "Jump_",
                    |l, m| landed(l, m).is_some_and(|h| h > 3.2),
                    |l, _| {
                        if l.free() && !l.me().input.held(b::JUMP) || matches!(l.me().action, Action::JumpSquat { .. }) {
                            keys(&[Act::Jump])
                        } else {
                            NONE
                        }
                    },
                ),
                step(
                    "Double jump",
                    "Jump > AIR Jump",
                    |l, _| l.cue(|c| *c == Cue::AirJump),
                    |l, _| {
                        if l.free() || l.me().action == Action::Air && l.me().frame > 12 {
                            l.tap(Act::Jump)
                        } else {
                            NONE
                        }
                    },
                ),
                step(
                    "Fast fall",
                    "Jump_ > PEAK Drop",
                    |l, _| l.cue(|c| *c == Cue::FastFall),
                    |l, _| match l.me().action {
                        Action::Air if l.me().vel.y < 0.0 => l.tap(Act::Drop),
                        _ if l.free() => l.tap(Act::Jump),
                        _ => NONE,
                    },
                ),
                step(
                    "Short hop, fast fall",
                    "Jump > PEAK Drop",
                    |l, m| landed(l, m).is_some_and(|h| h < 1.8) && m.flag,
                    |l, _| match l.me().action {
                        Action::Air if l.me().vel.y < 0.0 => l.tap(Act::Drop),
                        _ if l.free() => l.tap(Act::Jump),
                        _ => NONE,
                    },
                ),
            ],
        ),
        lesson(
            "Platforms and the edge",
            "You pass up through a platform and land on it. Falling past the edge, you catch it.",
            vec![
                step(
                    "Onto a platform",
                    "any_ > Jump_",
                    |l, _| l.me().grounded && l.me().pos.y > 2.5,
                    |l, _| climb(l),
                ),
                step(
                    "Drop through",
                    "Drop",
                    |l, m| {
                        m.flag |= l.me().grounded && l.me().pos.y > 2.5;
                        m.flag && !l.me().grounded && l.me().input.held(b::DOWN)
                    },
                    |l, m| match l.me().grounded {
                        true if l.me().pos.y < 2.5 => climb(l),
                        true if m.t > 25 => l.tap(Act::Drop),
                        true => NONE,
                        false => climb(l),
                    },
                ),
                step(
                    "Catch the edge",
                    "any_ > EDGE any_",
                    |l, _| l.me().action == Action::Ledge,
                    |l, _| overboard(l),
                ),
                step(
                    "Climb up",
                    "EDGE any_",
                    |l, _| matches!(l.me().action, Action::Climb { .. }),
                    |l, _| match l.me().action {
                        Action::Ledge if l.me().frame < 20 => NONE,
                        Action::Ledge => l.go(-flat(l.me().pos)),
                        _ => overboard(l),
                    },
                ),
            ],
        ),
        Lesson {
            gap: 2.4,
            ..lesson(
                "Quick attacks",
                "Fast, safe, and the start of most strings.",
                vec![
                    step("Jab", "Attack", |l, _| l.hit(Move::Jab1), |l, _| l.up_to(1.2, l.tap(Act::Attack))),
                    step(
                        "Second jab",
                        "Attack > Attack",
                        |l, _| l.hit(Move::Jab2),
                        |l, _| l.up_to(1.2, l.tap(Act::Attack)),
                    ),
                    step(
                        "Third jab",
                        "Attack > Attack > Attack",
                        |l, _| l.hit(Move::Jab3),
                        |l, _| l.up_to(1.3, l.tap(Act::Attack)),
                    ),
                    step(
                        "Forward tilt",
                        "Walk_ + to_ + Attack",
                        |l, _| l.hit(Move::ForwardTilt),
                        |l, _| l.up_to(1.4, l.go(l.to()).with(Act::Walk).and(l.tap(Act::Attack))),
                    ),
                    step(
                        "Up tilt",
                        "Upward",
                        |l, _| l.hit(Move::UpTilt),
                        |l, _| l.up_to(1.1, l.tap(Act::Upward)),
                    ),
                    step(
                        "Down tilt",
                        "Drop_ + Attack",
                        |l, _| l.hit(Move::DownTilt),
                        |l, _| l.up_to(1.2, keys(&[Act::Drop]).and(l.tap(Act::Attack))),
                    ),
                    step("Dash attack", "to_ > Attack", |l, _| l.hit(Move::DashAttack), dash_attack),
                ],
            )
        },
        Lesson {
            gap: 2.0,
            ..lesson(
                "Smashes",
                "Slow and strong: they end strings and take stocks. Hold one to charge it.",
                vec![
                    step(
                        "Forward smash",
                        "SmashRight",
                        |l, _| l.hit(Move::ForwardSmash),
                        |l, m| l.up_to(1.4, if m.t % 40 < 3 { l.smash() } else { NONE }),
                    ),
                    step(
                        "Up smash",
                        "SmashUp",
                        |l, _| l.hit(Move::UpSmash),
                        |l, m| l.up_to(1.0, if m.t % 40 < 3 { keys(&[Act::SmashUp]) } else { NONE }),
                    ),
                    step(
                        "Down smash",
                        "SmashDown",
                        |l, _| l.hit(Move::DownSmash),
                        |l, m| l.up_to(1.2, if m.t % 40 < 3 { keys(&[Act::SmashDown]) } else { NONE }),
                    ),
                    step(
                        "Charge it",
                        "SmashRight_",
                        |l, _| l.me().charge >= 40,
                        |l, _| {
                            if l.free() || matches!(l.me().action, Action::Attack { .. }) {
                                l.smash()
                            } else {
                                NONE
                            }
                        },
                    ),
                ],
            )
        },
        Lesson {
            gap: 2.4,
            ..lesson(
                "Attacks in the air",
                "The way you hold picks the attack, counted from where you face.",
                vec![
                    step(
                        "Neutral air",
                        "AIR Attack",
                        |l, _| l.swing(Move::Nair),
                        |l, _| l.leap(l.tap(Act::Attack)),
                    ),
                    step(
                        "Forward air",
                        "AIR to_ + Attack",
                        |l, _| l.swing(Move::Fair),
                        |l, _| l.leap(l.go(l.me().facing).and(l.tap(Act::Attack))),
                    ),
                    step(
                        "Back air",
                        "AIR away_ + Attack",
                        |l, _| l.swing(Move::Bair),
                        |l, _| l.leap(l.go(-l.me().facing).and(l.tap(Act::Attack))),
                    ),
                    step(
                        "Up air",
                        "AIR Upward",
                        |l, _| l.swing(Move::Uair),
                        |l, _| l.leap(l.tap(Act::Upward)),
                    ),
                    step(
                        "Down air",
                        "AIR Drop_ + Attack",
                        |l, _| l.swing(Move::Dair),
                        |l, _| l.leap(keys(&[Act::Drop]).and(l.tap(Act::Attack))),
                    ),
                ],
            )
        },
        Lesson {
            foe: Foe::Smashes,
            gap: 3.0,
            ..lesson(
                "Defence",
                "A shield stops anything but a grab, and wears down while it is up.",
                vec![
                    step(
                        "Block",
                        "Shield_",
                        |l, _| blocked(l, false),
                        |l, _| if winding(l).is_some() { keys(&[Act::Shield]) } else { NONE },
                    ),
                    step(
                        "Shield grab",
                        "Shield_ > HIT Attack",
                        |l, _| matches!(l.me().action, Action::Holding { .. }),
                        |l, _| match l.me().action {
                            Action::ShieldStun { .. } => keys(&[Act::Shield]).and(l.tap(Act::Attack)),
                            _ if winding(l).is_some_and(|f| f < 40) => keys(&[Act::Shield]),
                            _ => NONE,
                        },
                    ),
                    step(
                        "Perfect block",
                        "HIT Shield_",
                        |l, _| blocked(l, true),
                        |l, _| {
                            if winding(l).is_some_and(|f| f >= 22) {
                                keys(&[Act::Shield])
                            } else {
                                NONE
                            }
                        },
                    ),
                    step(
                        "Spot dodge",
                        "Shield_ + Drop",
                        |l, _| l.me().action == Action::SpotDodge,
                        |l, _| match l.me().action {
                            Action::Shield if l.me().frame > 4 => keys(&[Act::Shield, Act::Drop]),
                            _ if l.free() || l.me().action == Action::Shield => keys(&[Act::Shield]),
                            _ => NONE,
                        },
                    ),
                    step(
                        "Roll",
                        "Shield_ + any",
                        |l, _| matches!(l.me().action, Action::Roll { .. }),
                        |l, _| match l.me().action {
                            Action::Shield if l.me().frame > 4 => keys(&[Act::Shield]).and(l.go(round(l))),
                            _ if l.free() || l.me().action == Action::Shield => keys(&[Act::Shield]),
                            _ => NONE,
                        },
                    ),
                    step(
                        "Air dodge",
                        "AIR Shield",
                        |l, _| matches!(l.me().action, Action::AirDodge { .. }),
                        |l, _| match l.me().action {
                            Action::Air if l.me().frame > 10 => l.tap(Act::Shield),
                            _ if l.free() => l.tap(Act::Jump),
                            _ => NONE,
                        },
                    ),
                ],
            )
        },
        lesson(
            "Wavedash",
            "Dodge into the ground right out of a jump, and you slide, free to act.",
            vec![
                step("Wavedash", "Jump > any_ + Shield", |l, m| waved(l, m, 1), wavedash),
                step("Three in a row", "Jump > any_ + Shield x3", |l, m| waved(l, m, 3), wavedash),
            ],
        ),
        Lesson {
            gap: 2.0,
            ..lesson(
                "Grabs",
                "A grab goes through a shield. Down and up lead on to more, forward and back send them away.",
                vec![
                    step(
                        "Grab",
                        "Grab",
                        |l, _| matches!(l.me().action, Action::Holding { .. }),
                        |l, _| l.hold(NONE),
                    ),
                    step(
                        "Down throw",
                        "Grab > Drop",
                        |l, _| l.threw(Throw::Down),
                        |l, _| l.hold(l.tap(Act::Drop)),
                    ),
                    step(
                        "Up throw",
                        "Grab > Jump",
                        |l, _| l.threw(Throw::Up),
                        |l, _| l.hold(l.tap(Act::Jump)),
                    ),
                    step(
                        "Forward throw",
                        "Grab > to",
                        |l, _| l.threw(Throw::Forward),
                        |l, _| l.hold(l.go(l.me().facing)),
                    ),
                    step(
                        "Back throw",
                        "Grab > away",
                        |l, _| l.threw(Throw::Back),
                        |l, _| l.hold(l.go(-l.me().facing)),
                    ),
                ],
            )
        },
        Lesson {
            gap: 2.0,
            foe: Foe::Hops,
            ..lesson(
                "Grabs in the air",
                "Both in the air, you can take hold there. You hang for a moment: pick a way to throw.",
                vec![
                    step(
                        "Air grab",
                        "AIR Grab",
                        |l, _| matches!(l.me().action, Action::Holding { .. }) && !l.me().grounded,
                        |l, _| air_grab(l, NONE),
                    ),
                    step(
                        "Any way you point",
                        "AIR Grab > any",
                        |l, _| l.threw(Throw::AirSide),
                        |l, _| air_grab(l, l.go(round(l))),
                    ),
                    step(
                        "Up",
                        "AIR Grab > Jump",
                        |l, _| l.threw(Throw::AirUp),
                        |l, _| air_grab(l, l.tap(Act::Jump)),
                    ),
                    step(
                        "Slam",
                        "AIR Grab > Drop",
                        |l, _| l.threw(Throw::AirDown),
                        |l, _| air_grab(l, l.tap(Act::Drop)),
                    ),
                    step(
                        "Chase it",
                        "AIR Grab > Drop > LAND Drop_ + Attack",
                        |l, m| {
                            m.flag |= l.threw(Throw::AirDown);
                            m.flag
                                && l.hit(Move::DownTilt)
                                    | l.hit(Move::Jab1)
                                    | l.hit(Move::DashAttack)
                                    | l.hit(Move::ForwardTilt)
                                    | l.hit(Move::DownSmash)
                        },
                        |l, _| match l.foe().action {
                            Action::Down | Action::GetUp { .. } if l.me().grounded => {
                                l.up_to(1.1, keys(&[Act::Drop]).and(l.tap(Act::Attack)))
                            }
                            Action::Hurt { .. } | Action::Down | Action::GetUp { .. } => NONE,
                            _ => air_grab(l, l.tap(Act::Drop)),
                        },
                    ),
                ],
            )
        },
        lesson(
            "Electricity",
            "Specials spend energy, and hitting with fists and feet earns it. Empty, you black out. Too full, you do as well.",
            vec![
                step(
                    "Bolt",
                    "Special",
                    |l, _| l.cue(|c| *c == Cue::Fire),
                    |l, _| if l.free() { l.tap(Act::Special) } else { NONE },
                ),
                step(
                    "Rush",
                    "to_ + Special",
                    |l, _| l.swing(Move::Rush),
                    |l, _| {
                        if l.free() {
                            l.go(l.to()).with(Act::Walk).and(l.tap(Act::Special))
                        } else {
                            NONE
                        }
                    },
                ),
                step(
                    "Lightning rise",
                    "Jump_ + Special",
                    |l, _| l.swing(Move::Rise),
                    |l, _| match l.me().action {
                        Action::Air | Action::JumpSquat { .. } => keys(&[Act::Jump]).and(l.tap(Act::Special)),
                        _ if l.free() => keys(&[Act::Jump]),
                        _ => NONE,
                    },
                ),
                step(
                    "Discharge",
                    "Drop_ + Special",
                    |l, _| l.cue(|c| matches!(c, Cue::Discharge(_))),
                    |l, _| {
                        if l.free() {
                            keys(&[Act::Drop]).and(l.tap(Act::Special))
                        } else {
                            NONE
                        }
                    },
                ),
            ],
        ),
        lesson(
            "Flying",
            "Flying drinks energy, so come down before it runs out.",
            vec![
                step(
                    "Take off",
                    "Jump_",
                    |l, m| lasts(m, l.me().action == Action::Fly, 20),
                    |l, _| l.fly(keys(&[Act::Jump])),
                ),
                step(
                    "Hover",
                    "Jump_ > FREE",
                    |l, m| lasts(m, l.me().action == Action::Fly && !l.me().input.held(b::JUMP), 25),
                    |l, _| l.fly(NONE),
                ),
                step(
                    "Spin",
                    "FLY Attack",
                    |l, _| l.swing(Move::SkySpin),
                    |l, _| l.fly(l.tap(Act::Attack)),
                ),
                step(
                    "Lance",
                    "FLY any_ + Attack",
                    |l, _| l.swing(Move::SkyLance),
                    |l, _| l.fly(l.go(round(l)).and(l.tap(Act::Attack))),
                ),
                step(
                    "Round them",
                    "FLY Up_",
                    |l, m| {
                        let f = l.me();
                        lasts(m, f.action == Action::Fly && flat(f.vel).dot(f.ahead.perp()).abs() > 0.1, 30)
                    },
                    |l, _| match l.me().action {
                        Action::Fly => keys(&[Act::Up, Act::Jump]),
                        _ => l.fly(NONE),
                    },
                ),
                step("Arc", "FLY Upward", |l, _| l.swing(Move::SkyArc), |l, _| l.fly(l.tap(Act::Upward))),
                step(
                    "Drop",
                    "FLY Drop_ + Attack",
                    |l, _| l.swing(Move::SkyDrop),
                    |l, _| l.fly(keys(&[Act::Drop]).and(l.tap(Act::Attack))),
                ),
            ],
        ),
        Lesson {
            gap: 2.0,
            string: true,
            percent: [0.0, 30.0],
            ..lesson(
                "First string",
                "Hit them again before they can act. The count over their plate says it held.",
                vec![
                    step(
                        "Down throw",
                        "Grab > Drop",
                        |l, _| l.threw(Throw::Down),
                        |l, _| follow(l, l.hold(l.tap(Act::Drop))),
                    ),
                    step(
                        "Up tilt",
                        "Upward",
                        |l, _| l.hit(Move::UpTilt),
                        |l, _| follow(l, l.tap(Act::Upward)),
                    ),
                    step(
                        "Down tilt",
                        "Drop_ + Attack",
                        |l, _| l.hit(Move::DownTilt),
                        |l, _| follow(l, keys(&[Act::Drop]).and(l.tap(Act::Attack))),
                    ),
                ],
            )
        },
        Lesson {
            gap: 6.0,
            string: true,
            percent: [0.0, 35.0],
            ..lesson(
                "Longer string",
                "A dash attack that lands leaves time for a grab.",
                vec![
                    step("Dash attack", "to_ > Attack", |l, _| l.hit(Move::DashAttack), dash_attack),
                    step(
                        "Down throw",
                        "Grab > Drop",
                        |l, _| l.threw(Throw::Down),
                        |l, _| match l.me().action {
                            Action::Holding { .. } if l.me().frame > 6 => l.tap(Act::Drop),
                            Action::Holding { .. } | Action::Throwing { .. } => NONE,
                            _ => follow(l, l.tap(Act::Grab)),
                        },
                    ),
                    step(
                        "Up tilt",
                        "Upward",
                        |l, _| l.hit(Move::UpTilt),
                        |l, _| follow(l, l.tap(Act::Upward)),
                    ),
                    step(
                        "Up smash",
                        "SmashUp",
                        |l, _| l.hit(Move::UpSmash),
                        |l, m| follow(l, if m.t % 6 < 3 { keys(&[Act::SmashUp]) } else { NONE }),
                    ),
                ],
            )
        },
        Lesson {
            foe: Foe::Smashes,
            gap: 3.0,
            percent: [5.0, 0.0],
            ..lesson(
                "Taking a hit",
                "Everything stops for a moment when a hit lands. What the stick does in that moment decides where you go.",
                vec![
                    step(
                        "Crouch it",
                        "Drop_ > HIT",
                        |l, m| {
                            let took = l.taken().is_some() && m.flag;
                            m.flag = l.me().action == Action::Crouch;
                            took
                        },
                        |_, _| keys(&[Act::Drop]),
                    ),
                    step(
                        "Bend the launch",
                        "HIT any_",
                        |l, m| {
                            if let Some(way) = l.taken() {
                                m.way = way;
                            }
                            let f = l.me();
                            m.way != Vec3::ZERO && f.hitlag == 0 && f.knock.length() > 0.05 && f.knock.normalize().dot(m.way) < 0.985
                        },
                        |l, _| {
                            let k = flat(l.me().knock);
                            if l.me().hitlag > 0 { l.go(Vec2::new(-k.y, k.x)) } else { NONE }
                        },
                    ),
                    step(
                        "Push yourself",
                        "HIT any > any",
                        |l, _| l.me().hitlag > 0 && l.me().nudged >= 1.9,
                        |l, _| match l.me().hitlag {
                            0 => NONE,
                            n if n % 4 < 2 => l.go(-l.to()),
                            _ => NONE,
                        },
                    ),
                    step(
                        "Tech",
                        "LAND Shield",
                        |l, _| l.cue(|c| *c == Cue::Tech),
                        |l, _| {
                            let f = l.me();
                            if matches!(f.action, Action::Hurt { .. }) && f.vel.y + f.knock.y < 0.0 && f.pos.y < 1.0 {
                                l.tap(Act::Shield)
                            } else {
                                NONE
                            }
                        },
                    ),
                    step(
                        "Tech and roll",
                        "LAND Shield + any_",
                        |l, _| l.cue(|c| *c == Cue::Tech) && matches!(l.me().action, Action::Tech { dir } if dir != Vec2::ZERO),
                        |l, _| {
                            let f = l.me();
                            if matches!(f.action, Action::Hurt { .. }) && f.vel.y + f.knock.y < 0.0 && f.pos.y < 1.0 {
                                l.go(-flat(f.pos).normalize_or(l.to())).and(l.tap(Act::Shield))
                            } else {
                                NONE
                            }
                        },
                    ),
                ],
            )
        },
        Lesson {
            foe: Foe::Rises,
            kind: Kind::Third,
            gap: 1.6,
            percent: [20.0, 0.0],
            slow: true,
            ..lesson(
                "Slipping out",
                "A move of many hits drags you along. See it coming and you get out. Mashing does not help.",
                vec![step(
                    "Slip out",
                    "any > HIT any",
                    |l, _| l.cue(|c| *c == Cue::Slip),
                    |l, _| {
                        let f = l.me();
                        let away = -l.to().normalize_or(Vec2::X);
                        match winding(l) {
                            // Let go, and push again before it ends.
                            _ if matches!(f.action, Action::Hurt { .. }) && f.hitlag > 0 => {
                                if f.hitlag < 4 {
                                    l.go(Vec2::new(-away.y, away.x))
                                } else {
                                    NONE
                                }
                            }
                            // Just before it hits. Any sooner and he is gone, which is no way to show it.
                            Some(3) if !matches!(f.action, Action::Hurt { .. }) => l.go(away),
                            _ => NONE,
                        }
                    },
                )],
            )
        },
    ]
}

/// No steps at all: somebody to try things on.
pub fn practice() -> Lesson {
    lesson("Free practice", "Do as you like. The robot stands still.", vec![])
}

/// Runs up from a distance.
fn dash_attack(l: &Look, m: &Memo) -> Held {
    let f = l.me();
    let (to, gap) = (l.to(), l.to().length());
    match f.action {
        Action::Dash | Action::Run if f.facing.dot(to.normalize_or_zero()) > 0.7 && gap < 2.6 && f.frame > 4 => {
            l.go(to).and(l.tap(Act::Attack))
        }
        Action::Attack { .. } => NONE,
        _ if l.foe().action != Action::Idle => NONE,
        Action::Dash | Action::Run if f.facing.dot(to.normalize_or_zero()) > 0.7 => l.go(to),
        _ if gap < 4.0 && m.t % 200 < 80 => l.go(if flat(f.pos).length() > 7.0 { -flat(f.pos) } else { -to }),
        _ => l.go(to),
    }
}

/// After somebody who has just been hit: get close, then `then`.
fn follow(l: &Look, then: Held) -> Held {
    let (gap, up) = (l.to().length(), l.foe().pos.y - l.me().pos.y);
    let f = l.me();
    // Not a moment too soon, or it would come out as something else.
    let busy = match f.action {
        Action::Attack { .. } => f.move_data().is_some_and(|(_, d)| f.frame + 1 < d.iasa.min(d.after_hit)),
        Action::Throwing { t } => f.frame + 1 < t.total(),
        _ => false,
    };
    if busy && matches!(l.foe().action, Action::Hurt { .. }) {
        return NONE;
    }
    if !matches!(l.foe().action, Action::Hurt { .. }) || gap < 1.25 && up < 1.9 {
        then
    } else if gap >= 1.25 {
        l.go(l.to())
    } else {
        NONE
    }
}

/// Up with somebody who jumps, take hold, then `then`.
fn air_grab(l: &Look, then: Held) -> Held {
    let (f, o) = (l.me(), l.foe());
    let gap = l.to().length();
    match f.action {
        Action::Holding { .. } if f.frame > 8 => then,
        _ if l.free() && gap > 0.9 => l.go(l.to()).with(Act::Walk),
        _ if l.free() && matches!(o.action, Action::JumpSquat { .. }) => keys(&[Act::Jump]),
        Action::JumpSquat { .. } => keys(&[Act::Jump]),
        Action::Air if !o.grounded && f.frame > 2 && (o.pos.y - f.pos.y).abs() < 0.6 => l.tap(Act::Grab),
        _ => NONE,
    }
}

fn wavedash(l: &Look, _: &Memo) -> Held {
    match l.me().action {
        Action::Air => l.go(round(l)).and(l.tap(Act::Shield)),
        _ if l.free() => l.tap(Act::Jump),
        _ => NONE,
    }
}

/// Slides that came out of a dodge into the ground.
fn waved(l: &Look, m: &mut Memo, times: u32) -> bool {
    let f = l.me();
    if m.flag && f.grounded && flat(f.vel).length() > 0.05 {
        m.n += 1;
    }
    m.flag = matches!(f.action, Action::AirDodge { .. }) && f.frame < 12;
    m.n >= times
}

/// Where a lesson is, by itself: which step, and what it has noted so far.
#[derive(Default)]
pub struct Course {
    pub at: usize,
    pub memo: Memo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    /// A step was finished.
    Done,
    /// The string broke, so everything goes back to where it began.
    Over,
}

impl Lesson {
    /// A fresh fight to learn it in.
    pub fn world(&self) -> World {
        let mut w = World::at(Arena::floating(), [Kind::Third, self.kind]);
        // The way they face is clear of platforms.
        for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
            let f = &mut w.fighters[i];
            f.pos = Vec3::new(0.0, 0.0, side * self.gap * 0.5);
            f.prev = f.pos;
            f.facing = Vec2::new(0.0, -side);
            f.percent = self.percent[i];
        }
        w
    }

    /// What the opponent does now.
    pub fn puppet(&self, w: &World) -> Input {
        let (f, you) = (&w.fighters[1], &w.fighters[0]);
        let to = flat(you.pos - f.pos);
        let reach = match self.foe {
            Foe::Still => return Input::default(),
            Foe::Smashes => 1.9,
            Foe::Rises => 0.9,
            Foe::Hops => 9.0,
        };
        if self.foe == Foe::Hops && (matches!(f.action, Action::JumpSquat { .. }) || !f.grounded && f.vel.y > 0.0) {
            return Input::new(Vec2::ZERO, Vec2::ZERO, b::JUMP);
        }
        // Jump has to stay down for the lightning to come up instead of the bolt.
        if self.foe == Foe::Rises && matches!(f.action, Action::JumpSquat { .. }) {
            return Input::new(Vec2::ZERO, Vec2::ZERO, b::JUMP | b::SPECIAL);
        }
        if !matches!(f.action, Action::Idle | Action::Walk) || !you.grounded || flat(you.pos).length() > 9.5 {
            return Input::default();
        }
        if to.length() > reach {
            return Input::new(to.normalize() * 0.6, Vec2::ZERO, 0);
        }
        // A moment to get ready, from when it stands still.
        if f.action != Action::Idle || f.frame < 45 {
            return Input::default();
        }
        match self.foe {
            Foe::Hops => Input::new(Vec2::ZERO, Vec2::ZERO, b::JUMP),
            Foe::Rises => Input::new(Vec2::ZERO, Vec2::ZERO, b::JUMP | b::SPECIAL),
            _ => Input::new(Vec2::ZERO, Vec2::X, 0),
        }
    }

    /// After a tick: notes what happened.
    pub fn follow(&self, c: &mut Course, l: &Look) -> Went {
        let Some(s) = self.steps.get(c.at) else { return Went::On };
        // Somebody who got away has to be caught from the start.
        if self.string && c.at > 0 && l.foe().strung == 0 {
            *c = Course::default();
            return Went::Over;
        }
        c.memo.t += 1;
        let done = (s.done)(l, &mut c.memo);
        if done {
            c.at += 1;
            c.memo = Memo::default();
        }
        if done { Went::Done } else { Went::On }
    }

    /// The keys that do the step it is at.
    pub fn show(&self, c: &Course, l: &Look) -> Held {
        // Back to the middle first, when a hit has sent it far.
        let mut held = if self.foe != Foe::Still && l.free() && flat(l.me().pos).length() > 6.0 {
            l.go(-flat(l.me().pos)).with(Act::Walk)
        } else {
            self.steps.get(c.at).map_or(NONE, |s| (s.show)(l, &c.memo))
        };
        for a in [Act::SmashLeft, Act::SmashRight] {
            if self.mouse && held.has(a) {
                held = held.without(a).with(Act::Smash);
            }
        }
        held
    }

    /// Where the mouse points while a step is shown, on the screen, if the step uses it.
    pub fn aim(&self, c: &Course, l: &Look) -> Option<Vec2> {
        let s = self.steps.get(c.at).filter(|_| self.mouse)?;
        let foe = Vec2::X * seen(l.to(), l.forward).x.signum();
        symbols(s.keys).find_map(|x| match x {
            Symbol::Point(Way::Any) => s.aim.map(|d| Vec2::from_angle(d.to_radians())),
            Symbol::Point(Way::To) => Some(foe),
            Symbol::Point(Way::Away) => Some(-foe),
            Symbol::Point(Way::Up) => Some(Vec2::Y),
            Symbol::Point(Way::Down) => Some(Vec2::NEG_Y),
            _ => None,
        })
    }

    /// Between strings everybody is as fresh as they started.
    pub fn tend(&self, w: &mut World) {
        let (you, foe) = (&w.fighters[0], &w.fighters[1]);
        let lost = foe.pos.y > 1.0 && you.pos.y < 1.0 || flat(foe.pos).length() > 8.0;
        if lost && you.grounded && foe.action == Action::Idle && foe.frame > 20 {
            // Back to where you can get at each other.
            let to = flat(you.pos);
            let at = to - to.normalize_or(Vec2::NEG_Y) * self.gap.max(2.0);
            let foe = &mut w.fighters[1];
            foe.pos = Vec3::new(at.x, 0.0, at.y);
            foe.prev = foe.pos;
        }
        for (i, f) in w.fighters.iter_mut().enumerate() {
            // Nobody should black out from doing too well, except where that is the point.
            f.energy = f.energy.min(85.0);
            if matches!(f.action, Action::Idle | Action::Walk | Action::Run) && f.grounded && f.frame > 20 {
                f.percent = self.percent[i];
                f.energy = f.energy.clamp(60.0, 80.0);
                f.shield = f.shield.max(40.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{Past, steers};

    /// The way the camera looks.
    fn camera(w: &World) -> Vec2 {
        dreamland_fight::world::up(w.line)
    }

    /// For the mouse and for the keyboard alone.
    fn both() -> impl Iterator<Item = Lesson> {
        all(false).into_iter().chain(all(true))
    }

    /// Every lesson can be finished by doing what it shows.
    #[test]
    fn every_lesson_shows_how_to_finish_it() {
        let mut stuck = vec![];
        for lesson in both() {
            let mut w = lesson.world();
            let (mut c, mut t, mut past) = (Course::default(), 0, Past::default());
            let mut stick = Vec2::ZERO;
            let mut spent = 0;
            while c.at < lesson.steps.len() && spent < 2400 && t < 9000 {
                let forward = camera(&w);
                let held = lesson.show(&c, &Look { w: &w, stick, forward });
                let (input, screen) = held.input(
                    forward,
                    &mut past,
                    lesson.aim(&c, &Look { w: &w, stick, forward }),
                    steers(&w.fighters[0]),
                );
                stick = screen;
                let foe = lesson.puppet(&w);
                w.step([input, foe]);
                match lesson.follow(&mut c, &Look { w: &w, stick, forward }) {
                    Went::Done => spent = 0,
                    Went::Over => w = lesson.world(),
                    Went::On => {}
                }
                if w.events.iter().any(|e| matches!(e, Event::Ko { .. })) {
                    w = lesson.world();
                }
                lesson.tend(&mut w);
                (t, spent) = (t + 1, spent + 1);
            }
            match lesson.steps.get(c.at) {
                None => println!("{}: {t} ticks", lesson.name),
                Some(s) => stuck.push(format!("{}: {} [{:?}]", lesson.name, s.name, w.fighters[0].action)),
            }
        }
        assert!(stuck.is_empty(), "\n{}", stuck.join("\n"));
    }

    /// Each step can be shown by itself too, from the start of a fight.
    #[test]
    fn every_step_can_be_shown_alone() {
        for lesson in both().filter(|l| !l.string) {
            for (at, s) in lesson.steps.iter().enumerate() {
                let (mut w, mut past, mut stick) = (lesson.world(), Past::default(), Vec2::ZERO);
                let mut c = Course { at, ..Default::default() };
                let done = (0..1500).any(|_| {
                    let forward = camera(&w);
                    let held = lesson.show(&c, &Look { w: &w, stick, forward });
                    let (input, screen) = held.input(
                        forward,
                        &mut past,
                        lesson.aim(&c, &Look { w: &w, stick, forward }),
                        steers(&w.fighters[0]),
                    );
                    stick = screen;
                    let foe = lesson.puppet(&w);
                    w.step([input, foe]);
                    let went = lesson.follow(&mut c, &Look { w: &w, stick, forward });
                    let fell = w.events.iter().any(|e| matches!(e, Event::Ko { who: 0, .. }));
                    assert!(!fell, "{}: {} is shown by falling off", lesson.name, s.name);
                    if w.events.iter().any(|e| matches!(e, Event::Ko { .. })) {
                        w = lesson.world();
                    }
                    lesson.tend(&mut w);
                    went == Went::Done
                });
                assert!(done, "{}: {}", lesson.name, s.name);
            }
        }
    }

    /// Out of the first one, with the hit taken: not by running away, and not at the tenth try.
    #[test]
    fn slipping_out_is_shown_at_once() {
        for lesson in both().filter(|l| l.name == "Slipping out") {
            let (mut w, mut past, mut c) = (lesson.world(), Past::default(), Course::default());
            let mut hit = false;
            for t in 0.. {
                let forward = camera(&w);
                let look = Look {
                    w: &w,
                    stick: Vec2::ZERO,
                    forward,
                };
                let held = lesson.show(&c, &look);
                let (input, _) = held.input(forward, &mut past, lesson.aim(&c, &look), steers(&w.fighters[0]));
                let foe = lesson.puppet(&w);
                w.step([input, foe]);
                hit |= w.events.iter().any(|e| matches!(e, Event::Hit { who: 0, .. }));
                let look = Look {
                    w: &w,
                    stick: Vec2::ZERO,
                    forward,
                };
                if lesson.follow(&mut c, &look) == Went::Done {
                    break;
                }
                assert!(t < 100, "{:?}", w.fighters[0].action);
            }
            assert!(hit);
        }
    }

    #[test]
    fn every_symbol_means_something() {
        for s in both().flat_map(|l| l.steps) {
            for x in symbols(s.keys) {
                if let Symbol::When(w) = x {
                    let known = ["AIR", "PEAK", "LAND", "EDGE", "HIT", "FLY", "FREE", "x3"];
                    assert!(known.contains(&w), "{}: {w}", s.name);
                }
            }
        }
    }
}
