//! What links into what. For each first hit it plays on the way a person would (run, jump, fast fall,
//! cancel the landing) and searches for second hits that land before the victim can act again, and
//! then for whole strings of them. Also how long everyone stays in the air.
//!
//!   ./dev cargo run --release -p dreamland-fight --example combos [third|robot] [strings]

use dreamland_fight::data::{Throw, move_data};
use dreamland_fight::fighter::flat;
use dreamland_fight::{Action, Event, Input, Kind, Move, World, button as b};
use glam::{Vec2, Vec3};

const DAMAGE: [f32; 7] = [0.0, 15.0, 30.0, 45.0, 60.0, 80.0, 110.0];

/// How the victim holds the stick.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Di {
    None,
    Away,
    In,
}

const DIS: [Di; 3] = [Di::None, Di::Away, Di::In];

#[derive(Clone, Copy, Debug, PartialEq)]
enum First {
    Hit(Move),
    Throw(Throw),
}

fn stunned(w: &World) -> bool {
    w.fighters[1].helpless()
}

fn away(w: &World) -> Vec2 {
    flat(w.fighters[1].pos - w.fighters[0].pos)
}

fn victim(w: &World, di: Di) -> Input {
    let d = away(w).normalize_or_zero();
    let stick = match di {
        Di::None => Vec2::ZERO,
        Di::Away => d,
        Di::In => -d,
    };
    Input::new(stick, Vec2::ZERO, 0)
}

/// How to get there: jump for so many frames (0 stays on the ground), again on the way, fall fast, and
/// with the back to them.
#[derive(Clone, Copy, Debug)]
struct Way {
    jump: u32,
    again: bool,
    fast: bool,
    back: bool,
}

const WAYS: [Way; 8] = [
    Way {
        jump: 0,
        again: false,
        fast: false,
        back: false,
    },
    Way {
        jump: 0,
        again: false,
        fast: true,
        back: false,
    },
    Way {
        jump: 2,
        again: false,
        fast: false,
        back: false,
    },
    Way {
        jump: 2,
        again: false,
        fast: true,
        back: false,
    },
    Way {
        jump: 14,
        again: false,
        fast: false,
        back: false,
    },
    Way {
        jump: 14,
        again: true,
        fast: false,
        back: false,
    },
    Way {
        jump: 2,
        again: false,
        fast: false,
        back: true,
    },
    Way {
        jump: 14,
        again: false,
        fast: false,
        back: true,
    },
];

/// The input that asks for a move, given where the target is.
fn ask(m: Next, dir: Vec2) -> Input {
    use Move::*;
    let i = |s: Vec2, c: Vec2, k: u8| Input::new(s, c, k);
    match m {
        Next::Grab => i(Vec2::ZERO, Vec2::ZERO, b::GRAB),
        Next::Do(m) => match m {
            Jab1 | Nair | SkySpin => i(Vec2::ZERO, Vec2::ZERO, b::ATTACK),
            ForwardTilt | DashAttack | SkyLance => i(dir * 0.7, Vec2::ZERO, b::ATTACK),
            UpTilt => i(Vec2::ZERO, Vec2::Y * 0.5, b::ATTACK),
            DownTilt => i(Vec2::ZERO, Vec2::ZERO, b::ATTACK | b::DOWN),
            Dair => i(Vec2::ZERO, Vec2::NEG_Y, 0),
            ForwardSmash | Fair => i(Vec2::ZERO, Vec2::X, 0),
            UpSmash | Uair => i(Vec2::ZERO, Vec2::Y, 0),
            DownSmash => i(Vec2::ZERO, Vec2::NEG_Y, 0),
            Bair => i(dir, Vec2::ZERO, b::ATTACK),
            Rush => i(dir, Vec2::ZERO, b::SPECIAL),
            Rise => i(Vec2::ZERO, Vec2::Y, b::SPECIAL),
            Bolt => i(Vec2::ZERO, Vec2::ZERO, b::SPECIAL),
            _ => unreachable!("{m:?} is not asked for"),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Do(Move),
    Grab,
}

const GROUND: [Next; 9] = [
    Next::Do(Move::Jab1),
    Next::Do(Move::ForwardTilt),
    Next::Do(Move::UpTilt),
    Next::Do(Move::DownTilt),
    Next::Do(Move::ForwardSmash),
    Next::Do(Move::UpSmash),
    Next::Do(Move::Rush),
    Next::Do(Move::Rise),
    Next::Grab,
];
const AIR: [Next; 6] = [
    Next::Do(Move::Nair),
    Next::Do(Move::Fair),
    Next::Do(Move::Uair),
    Next::Do(Move::Dair),
    Next::Do(Move::Rush),
    Next::Do(Move::Rise),
];

/// Play on until the next hit is over, holding nothing but a landing cancel.
fn land(w: &World, m: Next, di: Di) -> Option<World> {
    let mut w = w.clone();
    let mut first = true;
    let before = w.fighters[1].strung;
    for i in 0..26 {
        let f = &w.fighters[0];
        let dir = away(&w).normalize_or(f.facing);
        let mut input = if first {
            ask(m, dir)
        } else {
            Input::new(dir * (away(&w).length() * 1.5).min(1.0), Vec2::ZERO, 0)
        };
        if !first && !f.grounded && f.pos.y < 0.6 && i % 6 == 5 {
            input.buttons |= b::SHIELD;
        }
        first = false;
        if !stunned(&w) {
            return None;
        }
        w.step([input, victim(&w, di)]);
        let took = |e: &Event| matches!(e, Event::Grab { by: 0, .. }) || matches!(e, Event::Hit { by: 0, strung, .. } if *strung > before);
        if w.events.iter().any(took) {
            return Some(w);
        }
        // Nothing came of it.
        if i == 1 {
            let f = &w.fighters[0];
            let out = f.move_data().is_some() || f.action == Action::Grab;
            if !out {
                return None;
            }
        }
    }
    None
}

/// Every second hit that lands in time, with the world just after it.
fn follow(w: &World, di: Di) -> Vec<(Next, World)> {
    let mut found: Vec<(Next, World)> = vec![];
    for way in WAYS {
        let mut w = w.clone();
        let (mut pressed, mut doubled, mut left) = (0, false, false);
        for i in 0..64u32 {
            if !stunned(&w) {
                break;
            }
            let f = &w.fighters[0];
            let busy = f
                .move_data()
                .is_some_and(|(_, d)| f.frame + 1 < d.iasa.min(if f.hit_groups != 0 { d.after_hit } else { 999 }))
                || matches!(f.action, Action::Land { lag } if f.frame + 1 < lag)
                || matches!(f.action, Action::Throwing { .. } | Action::JumpSquat { .. })
                || f.hitlag > 0;
            if !busy {
                for m in if f.grounded { &GROUND[..] } else { &AIR[..] } {
                    let bair = way.back && !f.grounded && *m == Next::Do(Move::Fair);
                    let m = if bair { Next::Do(Move::Bair) } else { *m };
                    if !found.iter().any(|(n, _)| *n == m)
                        && let Some(after) = land(&w, m, di)
                    {
                        found.push((m, after));
                    }
                }
            }
            // On the way: under where they will be in a moment.
            let o = &w.fighters[1];
            let to = flat(o.pos + (o.vel + o.knock) * 5.0 - f.pos - f.vel * 3.0);
            let mut stick = if to.length() > 0.55 { to.normalize() } else { to * 0.8 };
            let mut buttons = 0;
            if way.back && f.grounded && !busy && !left {
                // A step the other way first, to turn around.
                stick = -away(&w).normalize_or_zero();
                left = f.facing.dot(stick) > 0.7;
            }
            if way.jump > 0 && !busy && f.grounded && (!way.back || left) || pressed > 0 && pressed < way.jump {
                pressed += 1;
                buttons |= b::JUMP;
            } else if way.again && !doubled && !f.grounded && f.vel.y < 0.05 && !busy {
                doubled = true;
                buttons |= b::JUMP;
            } else if !f.grounded && f.move_data().is_some() && f.pos.y < 0.6 && i % 6 == 0 {
                buttons |= b::SHIELD;
            }
            if way.fast && !f.grounded && f.vel.y < 0.0 && !f.fast_fall && f.input.buttons & b::DOWN == 0 {
                buttons |= b::DOWN;
            }
            w.step([Input::new(stick, Vec2::ZERO, buttons), victim(&w, di)]);
        }
    }
    found
}

/// The first hit, up to the end of its freeze, from the heights an aerial is likely to land at.
fn starts(me: Kind, foe: Kind, m: First, percent: f32, di: Di) -> Vec<World> {
    let heights: &[f32] = match m {
        First::Hit(m) if aerial(m) => &[0.35, 0.7, 1.1, 1.7, 2.5, 3.4],
        _ => &[0.0],
    };
    heights.iter().filter_map(|h| start(me, foe, m, percent, di, *h)).collect()
}

fn aerial(m: Move) -> bool {
    matches!(m, Move::Nair | Move::Uair | Move::Dair | Move::Fair | Move::Bair)
}

fn start(me: Kind, foe: Kind, m: First, percent: f32, di: Di, height: f32) -> Option<World> {
    let mut w = World::new([me, foe]);
    let close = m == First::Hit(Move::Dair);
    w.fighters[0].pos = Vec3::new(0.0, height, 0.0);
    w.fighters[1].pos = Vec3::new(if close { 0.45 } else { 0.95 }, 0.0, 0.0);
    w.fighters[1].action = Action::Idle;
    w.fighters[1].grounded = true;
    w.fighters[0].facing = Vec2::X;
    w.fighters[1].facing = Vec2::NEG_X;
    w.fighters[1].percent = percent;
    if m == First::Hit(Move::Bair) {
        w.fighters[0].facing = Vec2::NEG_X;
    }
    let air = height > 0.0;
    w.fighters[0].grounded = !air;
    if air {
        // On the way down from a short hop.
        w.fighters[0].vel.y = -0.12;
    }
    w.fighters[0].action = match m {
        First::Hit(m) => Action::Attack { m, air },
        First::Throw(t) => {
            w.fighters[1].action = Action::Held;
            Action::Throwing { t }
        }
    };
    let mut landed = false;
    for i in 0..44 {
        let shield = if air && w.fighters[0].pos.y < 0.6 && i % 6 == 0 {
            b::SHIELD
        } else {
            0
        };
        w.step([
            Input::new(Vec2::ZERO, Vec2::ZERO, shield),
            if landed { victim(&w, di) } else { Input::default() },
        ]);
        landed |= w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. }));
        // All the hits of the move.
        let more = w.fighters[1].dragged > 0;
        if landed && !more && w.fighters[1].hitlag == 0 {
            return Some(w);
        }
    }
    None
}

/// The longest string there is: hits, damage, and what they were. Only the best few of each length are
/// followed, so it can miss some.
fn string(w: &World, di: Di, first: String) -> (u8, f32, String) {
    let mut now = vec![(w.clone(), first)];
    let mut best = (1, w.fighters[1].strung_damage, now[0].1.clone());
    for _ in 0..7 {
        let mut next: Vec<(World, String)> = vec![];
        for (w, names) in &now {
            for (m, mut after) in follow(w, di) {
                let mut name = names.clone() + " > " + &name(m);
                if m == Next::Grab {
                    // Down, which leads on.
                    for _ in 0..40 {
                        let down = if after.fighters[0].frame > 5 { b::DOWN } else { 0 };
                        after.step([Input::new(Vec2::ZERO, Vec2::ZERO, down), victim(&after, di)]);
                        if after.events.iter().any(|e| matches!(e, Event::Hit { .. })) {
                            break;
                        }
                    }
                    name += " > DownThrow";
                }
                next.push((after, name));
            }
        }
        // Most damage first.
        next.sort_by(|a, b| b.0.fighters[1].strung_damage.total_cmp(&a.0.fighters[1].strung_damage));
        next.truncate(5);
        let Some((w, names)) = next.first() else { break };
        best = (w.fighters[1].strung, w.fighters[1].strung_damage, names.clone());
        now = next;
    }
    best
}

fn name(m: Next) -> String {
    match m {
        Next::Do(m) => format!("{m:?}"),
        Next::Grab => "Grab".into(),
    }
}

fn short(m: Next) -> &'static str {
    match m {
        Next::Grab => "gr",
        Next::Do(m) => match m {
            Move::Jab1 => "jb",
            Move::ForwardTilt => "ft",
            Move::UpTilt => "ut",
            Move::DownTilt => "dt",
            Move::ForwardSmash => "FS",
            Move::UpSmash => "US",
            Move::Rush => "ru",
            Move::Rise => "ri",
            Move::Nair => "na",
            Move::Fair => "fa",
            Move::Bair => "ba",
            Move::Uair => "ua",
            Move::Dair => "da",
            _ => "??",
        },
    }
}

const FIRSTS: [First; 15] = [
    First::Hit(Move::Jab1),
    First::Hit(Move::Jab3),
    First::Hit(Move::ForwardTilt),
    First::Hit(Move::UpTilt),
    First::Hit(Move::DownTilt),
    First::Hit(Move::DashAttack),
    First::Hit(Move::Nair),
    First::Hit(Move::Fair),
    First::Hit(Move::Bair),
    First::Hit(Move::Uair),
    First::Hit(Move::Dair),
    First::Hit(Move::Rush),
    First::Throw(Throw::Down),
    First::Throw(Throw::Up),
    First::Throw(Throw::Forward),
];

/// One row of the table: what follows at each percentage, whatever the victim does with the stick.
fn row(me: Kind, foe: Kind, m: First) -> (String, usize) {
    let mut out = String::new();
    let mut linked = 0;
    for p in DAMAGE {
        let all: Vec<Vec<Next>> = DIS
            .iter()
            .map(|di| {
                let mut v: Vec<Next> = vec![];
                for w in starts(me, foe, m, p, *di) {
                    for (n, _) in follow(&w, *di) {
                        if !v.contains(&n) {
                            v.push(n);
                        }
                    }
                }
                v
            })
            .collect();
        // Any follow-up at all against each way of holding the stick, and what works without it.
        let sure = all.iter().all(|v| !v.is_empty());
        linked += usize::from(sure);
        let names: String = all[0].iter().map(|n| short(*n).to_string()).collect();
        out += &format!(" {}{:<30}", if sure { "*" } else { " " }, names);
    }
    (out, linked)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let me = if args.iter().any(|a| a == "robot") {
        Kind::Robot
    } else {
        Kind::Third
    };
    let strings = args.iter().any(|a| a == "strings");
    println!("{me:?}: what lands in time after a hit, at {DAMAGE:?} percent. * if something does however the victim holds the stick");
    let has = |m: &First| match m {
        First::Hit(m) => move_data(me, *m).is_some(),
        First::Throw(_) => me.stats().can_grab,
    };
    std::thread::scope(|s| {
        for foe in [Kind::Third, Kind::Robot, Kind::Flyer] {
            let rows: Vec<_> = FIRSTS
                .into_iter()
                .filter(has)
                .map(|m| (m, s.spawn(move || row(me, foe, m))))
                .collect();
            let (mut all, mut of) = (0, 0);
            for (m, t) in rows {
                let (line, n) = t.join().unwrap();
                println!("{foe:?} {:<12}{line}", label(m));
                all += n;
                of += DAMAGE.len();
            }
            println!("{foe:?}: {all} of {of} whatever the stick does");
        }
        if strings {
            let jobs: Vec<_> = FIRSTS
                .into_iter()
                .filter(has)
                .flat_map(|m| [0.0, 40.0, 80.0].map(|p| (m, p)))
                .map(|(m, p)| {
                    s.spawn(move || {
                        let best = |di| {
                            starts(me, Kind::Third, m, p, di)
                                .iter()
                                .map(|w| string(w, di, label(m)))
                                .max_by(|a, b| a.1.total_cmp(&b.1))
                                .map_or("-".into(), |(n, d, s)| format!("{n} hits {d:.0}%  {s}"))
                        };
                        format!("{p:>3}%  still: {}\n      away:  {}", best(Di::None), best(Di::Away))
                    })
                })
                .collect();
            for j in jobs {
                println!("{}", j.join().unwrap());
            }
        }
    });
    for kind in [Kind::Third, Kind::Robot] {
        for (name, hold, fast) in [("short", 2, false), ("full", 12, false), ("full, fast fall", 12, true)] {
            let mut w = World::new([kind, Kind::Third]);
            let (mut air, mut top, mut down) = (0, 0f32, false);
            for i in 0..140 {
                let f = &w.fighters[0];
                let drop = fast && !f.grounded && f.vel.y < 0.0 && !down;
                down |= drop;
                w.step([
                    Input::new(
                        Vec2::ZERO,
                        Vec2::ZERO,
                        if i < hold { b::JUMP } else { 0 } | if drop { b::DOWN } else { 0 },
                    ),
                    Input::default(),
                ]);
                air += u32::from(!w.fighters[0].grounded);
                top = top.max(w.fighters[0].pos.y);
            }
            println!("{kind:?} {name} jump: {top:.2} m high, {air} frames in the air");
        }
    }
}

fn label(m: First) -> String {
    match m {
        First::Hit(m) => format!("{m:?}"),
        First::Throw(t) => format!("{t:?}Throw"),
    }
}
