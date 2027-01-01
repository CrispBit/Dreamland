use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::button as b;
use dreamland_fight::data::{Throw, move_data};
use dreamland_fight::fighter::{Cue, START_ENERGY, flat};
use dreamland_fight::stage::{Disc, Stage};
use dreamland_fight::*;

fn close(kinds: [Kind; 2]) -> World {
    let mut w = World::new(kinds);
    w.fighters[0].pos = Vec3::new(0.0, 0.0, 0.6);
    w.fighters[1].pos = Vec3::new(0.0, 0.0, -0.6);
    w
}

/// The same with nothing over the floor.
fn open(kinds: [Kind; 2]) -> World {
    let s = Stage {
        platforms: vec![],
        ..(*Arena::floating()).clone()
    };
    World::at(s.into(), kinds)
}

/// A fight from left to right in the numbers too.
fn level(mut w: World) -> World {
    w.line = Vec2::X;
    w
}

fn press(buttons: u8) -> Input {
    Input {
        buttons,
        ..Input::default()
    }
}

fn toward(x: f32, z: f32, buttons: u8) -> Input {
    Input::new(Vec2::new(x, z), Vec2::ZERO, buttons)
}

const NONE: Input = Input {
    stick: [0, 0],
    cstick: [0, 0],
    buttons: 0,
};

fn run(w: &mut World, n: usize, f: impl Fn(usize) -> [Input; 2]) -> Vec<Event> {
    let mut out = vec![];
    for i in 0..n {
        w.step(f(i));
        out.extend(w.events.iter().copied());
    }
    out
}

fn hit(ev: &[Event], who: usize) -> bool {
    ev.iter().any(|e| matches!(e, Event::Hit { who: x, .. } if *x == who))
}

const T2: [Kind; 2] = [Kind::Third, Kind::Third];

#[test]
fn attack_beats_grab() {
    let mut w = close(T2);
    let ev = run(&mut w, 30, |i| {
        [press(if i == 0 { b::ATTACK } else { 0 }), press(if i == 0 { b::GRAB } else { 0 })]
    });
    assert!(hit(&ev, 1));
    assert!(!ev.iter().any(|e| matches!(e, Event::Grab { .. })));
}

#[test]
fn a_trade_hits_both_the_same() {
    let sweep = Input::new(Vec2::ZERO, Vec2::new(0.0, -1.0), 0);
    for i in [press(b::ATTACK), sweep] {
        let mut w = close([Kind::Third, Kind::Third]);
        let ev = run(&mut w, 60, |t| [if t == 0 { i } else { NONE }; 2]);
        assert!(hit(&ev, 0) && hit(&ev, 1), "{ev:?}");
        let [a, c] = &w.fighters;
        assert_eq!(a.percent, c.percent);
        assert!((a.pos.length() - c.pos.length()).abs() < 1e-3, "{} {}", a.pos, c.pos);
    }
}

/// Grab on tick 0 and then this, against somebody who mashes as fast as anybody could, or not at all.
/// What he did, blow by blow, and how the hold ended.
fn hold(kind: Kind, mash: bool, percent: f32, then: impl Fn(usize) -> Input) -> (usize, Option<Throw>) {
    let mut w = close([kind, Kind::Third]);
    w.fighters[1].percent = percent;
    let (mut blows, mut held) = (0, false);
    for i in 0..400usize {
        let out = if mash {
            press(if i.is_multiple_of(2) { b::ATTACK } else { b::SPECIAL })
        } else {
            NONE
        };
        w.step([if i == 0 { press(b::GRAB) } else { then(i) }, if held { out } else { NONE }]);
        held |= w.fighters[1].action == Action::Held;
        blows += w.events.iter().filter(|e| matches!(e, Event::Hit { by: 0, .. })).count();
        match w.fighters[0].action {
            Action::Throwing { t } => return (blows, Some(t)),
            Action::Land { .. } if held => return (blows, None),
            _ => {}
        }
    }
    panic!("{kind:?} holds on for ever");
}

const HOLDERS: [Kind; 2] = [Kind::Third, Kind::Ball];

#[test]
fn only_the_first_pummel_is_sure() {
    let mashing = |i: usize| press(if i.is_multiple_of(4) { b::ATTACK } else { 0 });
    for kind in HOLDERS {
        assert_eq!(hold(kind, true, 0.0, mashing), (1, None), "{kind:?}");
        let (more, end) = hold(kind, false, 0.0, mashing);
        assert!((3..8).contains(&more) && end.is_none(), "{kind:?}: {more} {end:?}");
        // The more they have taken, the longer they are held.
        assert!(hold(kind, false, 100.0, mashing).0 > more);
        assert_eq!(hold(kind, false, 0.0, |_| NONE), (0, None));
    }
}

/// A press on any of many frames gives the next pummel on the very same one.
#[test]
fn the_next_pummel_waits_for_its_turn() {
    for kind in HOLDERS {
        let blows = |second: usize| {
            let mut w = close([kind, Kind::Third]);
            (0..60)
                .filter(|&i| {
                    let button = if i == 0 || i == 7 { b::GRAB } else { 0 } | if i == second { b::ATTACK } else { 0 };
                    w.step([press(button), NONE]);
                    w.events.iter().any(|e| matches!(e, Event::Hit { .. }))
                })
                .collect::<Vec<_>>()
        };
        let best = (12..40).map(blows).filter(|b| b.len() == 2).min_by_key(|b| b[1]).expect("two");
        let window = (12..40).filter(|i| blows(*i) == best).count();
        println!("{kind:?}: {best:?}, {window} frames to press");
        assert!(window >= 15, "{kind:?}: {window}");
    }
}

#[test]
fn the_c_stick_throws_and_can_be_early() {
    let c = |x: f32, y: f32| Input::new(Vec2::ZERO, Vec2::new(x, y), 0);
    // The other stands ahead. Left and right are the picture's.
    let ahead = {
        let w = close(T2);
        w.fighters[0].facing.dot(w.line).signum()
    };
    for kind in HOLDERS {
        for (x, y, t) in [
            (ahead, 0.0, Throw::Forward),
            (-ahead, 0.0, Throw::Back),
            (0.0, 1.0, Throw::Up),
            (0.0, -1.0, Throw::Down),
        ] {
            let flick = |at: usize| move |i: usize| if (at..at + 2).contains(&i) { c(x, y) } else { NONE };
            // While the grab is still on its way, and in the hold.
            for at in [3, 6, 9, 14, 30] {
                assert_eq!(hold(kind, false, 0.0, flick(at)), (0, Some(t)), "{kind:?} on {at}");
            }
            // Out of a pummel, and nobody gets out in between.
            for at in 14..26 {
                let then = |i: usize| if i == 9 { press(b::ATTACK) } else { flick(at)(i) };
                assert_eq!(hold(kind, true, 0.0, then), (1, Some(t)), "{kind:?} on {at}");
            }
        }
    }
}

#[test]
fn grab_beats_shield() {
    let mut w = close(T2);
    let ev = run(&mut w, 30, |i| [press(if i == 6 { b::GRAB } else { 0 }), press(b::SHIELD)]);
    assert!(ev.iter().any(|e| matches!(e, Event::Grab { by: 0, who: 1 })));
}

#[test]
fn shield_beats_attack() {
    let mut w = close(T2);
    let ev = run(&mut w, 30, |i| [press(if i == 8 { b::ATTACK } else { 0 }), press(b::SHIELD)]);
    assert!(ev.iter().any(|e| matches!(e, Event::Block { who: 1, .. })));
    assert_eq!(w.fighters[1].percent, 0.0);
}

#[test]
fn spot_dodge_beats_grab() {
    let mut w = close(T2);
    let ev = run(&mut w, 40, |i| {
        let p2 = match i {
            0..4 => b::SHIELD,
            4..6 => b::SHIELD | b::DOWN,
            _ => 0,
        };
        [press(if i == 5 { b::GRAB } else { 0 }), press(p2)]
    });
    assert!(!ev.iter().any(|e| matches!(e, Event::Grab { .. })), "{ev:?}");
}

#[test]
fn c_down_spot_dodges_after_a_frame_of_shield() {
    let c = |buttons| Input::new(Vec2::ZERO, Vec2::NEG_Y, buttons);
    for kind in Kind::ALL.into_iter().filter(|k| *k != Kind::Flyer) {
        for tilt in [0, b::TILT] {
            // Both at once: the shield is there first.
            let mut w = open([kind, Kind::Third]);
            w.step([c(b::SHIELD | tilt), NONE]);
            assert_eq!(w.fighters[0].action, Action::Shield, "{kind:?}");
            w.step([press(b::SHIELD), NONE]);
            assert_eq!(w.fighters[0].action, Action::SpotDodge, "{kind:?}");

            // With the shield up already it is at once.
            let mut w = open([kind, Kind::Third]);
            run(&mut w, 10, |_| [press(b::SHIELD), NONE]);
            w.step([c(b::SHIELD | tilt), NONE]);
            assert_eq!(w.fighters[0].action, Action::SpotDodge, "{kind:?}");

            // Asked for while he still lands, or while a blocked hit holds him.
            for (busy, early) in [(Action::Land { lag: 12 }, 8), (Action::ShieldStun { frames: 12 }, 8)] {
                let mut w = open([kind, Kind::Third]);
                w.fighters[0].set(busy);
                let mut seen = vec![];
                for i in 0..20 {
                    w.step([if i == 12 - early { c(b::SHIELD | tilt) } else { press(b::SHIELD) }, NONE]);
                    let a = w.fighters[0].action;
                    if seen.last() != Some(&a) {
                        seen.push(a);
                    }
                }
                assert_eq!(seen, [busy, Action::Shield, Action::SpotDodge], "{kind:?}");
            }
        }
        // Without a shield it is still an attack.
        let mut w = open([kind, Kind::Third]);
        w.step([c(0), NONE]);
        assert_eq!(
            w.fighters[0].action,
            Action::Attack {
                m: Move::DownSmash,
                air: false
            },
            "{kind:?}"
        );
    }
    // An attack after it takes its place, and is a grab as ever.
    let mut w = open(T2);
    w.fighters[0].set(Action::ShieldStun { frames: 12 });
    run(&mut w, 20, |i| {
        let now = match i {
            5 => c(b::SHIELD),
            9 => press(b::SHIELD | b::ATTACK),
            _ => press(b::SHIELD),
        };
        [now, NONE]
    });
    assert_eq!(w.fighters[0].action, Action::Grab);
}

#[test]
fn robot_heavy_can_be_shielded_and_grabbed_for() {
    let mut w = close([Kind::Third, Kind::Robot]);
    let smash = Input::new(Vec2::ZERO, w.side(-flat(w.fighters[1].pos)), 0);
    let mut blocked = false;
    let mut punished = false;
    for i in 0..90 {
        let p1 = if blocked && i % 2 == 0 { b::SHIELD | b::ATTACK } else { b::SHIELD };
        w.step([press(p1), if i == 0 { smash } else { NONE }]);
        blocked |= w.events.iter().any(|e| matches!(e, Event::Block { who: 0, .. }));
        punished |= w.events.iter().any(|e| matches!(e, Event::Grab { by: 0, .. }));
    }
    assert!(blocked && punished);
    assert!(matches!(w.fighters[0].percent, 0.0));
}

/// Block a jab, or let go of the shield so many frames before it lands. Whether it was parried, and how
/// many frames sooner than the other he can act again.
fn let_go(before: usize) -> (bool, i32) {
    let mut start = close(T2);
    run(&mut start, 20, |_| [NONE; 2]);
    let jab = |i: usize| press(if i == 10 { b::ATTACK } else { 0 });
    let hits = {
        let mut w = start.clone();
        (0..40).find(|i| {
            w.step([press(b::SHIELD), jab(*i)]);
            w.events.iter().any(|e| matches!(e, Event::Block { .. }))
        })
    };
    let hits = hits.expect("the jab is blocked");
    let (mut w, mut parried, mut free) = (start, false, [None; 2]);
    for i in 0..90 {
        w.step([press(if i + before < hits { b::SHIELD } else { 0 }), jab(i)]);
        parried |= w.events.iter().any(|e| matches!(e, Event::Block { perfect: true, .. }));
        for (f, free) in w.fighters.iter().zip(&mut free) {
            if i > hits && f.action == Action::Idle && f.hitlag == 0 {
                free.get_or_insert(i as i32);
            }
        }
    }
    (parried, free[1].unwrap() - free[0].unwrap())
}

/// As in Ultimate: a hit in the first five frames after letting go.
#[test]
fn a_parry_is_letting_go_as_it_lands() {
    let all: Vec<_> = (0..12).map(|n| let_go(n).0).collect();
    assert_eq!(all.iter().filter(|p| **p).count(), 5, "{all:?}");
    let first = all.iter().position(|p| *p).unwrap();
    assert!(first <= 1 && all[first..first + 5].iter().all(|p| *p), "{all:?}");
    // It is worth something: he is free much sooner than after a block.
    let (parry, block) = (let_go(first + 1).1, let_go(0).1);
    assert!(first == 0 || parry > block + 6, "{parry} {block}");
    // Tapping shield over and over is no parry by itself, as it has to be up for a moment first.
    let mut w = close(T2);
    run(&mut w, 1, |_| [press(b::SHIELD), NONE]);
    run(&mut w, 2, |_| [NONE; 2]);
    assert_eq!(w.fighters[0].action, Action::Shield);
    run(&mut w, 2, |_| [NONE; 2]);
    assert_eq!(w.fighters[0].action, Action::Lower);
}

/// Letting go takes its time, but a jump, an up smash and the way up do not wait for it.
#[test]
fn what_comes_out_of_a_shield() {
    let up = w_up(World::new(T2).line);
    let after = |i: Input| {
        let mut w = close([Kind::Third, Kind::Robot]);
        w.fighters[1].pos.z = -9.0;
        run(&mut w, 12, |_| [press(b::SHIELD), NONE]);
        for n in 0..30 {
            w.step([if n == 0 { NONE } else { i }, NONE]);
            if !matches!(w.fighters[0].action, Action::Lower | Action::Shield | Action::Idle) {
                return (n, w.fighters[0].action);
            }
        }
        (99, Action::Idle)
    };
    let (n, a) = after(Input::new(up, Vec2::Y, b::ATTACK));
    assert!(n == 1 && matches!(a, Action::Attack { m: Move::UpSmash, .. }), "{n} {a:?}");
    let (n, a) = after(Input::new(up, Vec2::ZERO, b::SPECIAL));
    assert!(n == 1 && matches!(a, Action::Attack { m: Move::Rise, .. }), "{n} {a:?}");
    assert!(matches!(after(press(b::JUMP)), (1, Action::JumpSquat { .. })));
    // Anything else once it is down.
    let mut w = close([Kind::Third, Kind::Robot]);
    run(&mut w, 12, |_| [press(b::SHIELD), NONE]);
    let mut n = 0;
    while !matches!(w.fighters[0].action, Action::Attack { m: Move::Jab1, .. }) {
        w.step([press(if n > 0 && n % 2 == 0 { b::ATTACK } else { 0 }), NONE]);
        n += 1;
        assert!(n < 30);
    }
    assert!((11..14).contains(&n), "{n}");
}

/// Launched along a line with shield pressed on some ticks: what he does on reaching the floor or wall.
fn launched(mut w: World, knock: Vec3, shield: impl Fn(usize) -> bool) -> (World, Vec<Event>) {
    let f = &mut w.fighters[1];
    f.grounded = false;
    f.action = Action::Hurt { frames: 60, tumble: true };
    f.knock = knock;
    let mut ev = vec![];
    for i in 0..90 {
        w.step([NONE, press(if shield(i) { b::SHIELD } else { 0 })]);
        ev.extend(w.events.iter().copied());
        let over = !matches!(w.fighters[1].action, Action::Hurt { .. });
        if over {
            break;
        }
    }
    (w, ev)
}

#[test]
fn a_tech_has_to_be_timed() {
    let fall = |shield: &dyn Fn(usize) -> bool| {
        let mut w = World::at(dreamland_fight::stage::Arena::ring(9.0), T2);
        w.fighters[1].pos = Vec3::new(0.0, 6.0, -4.0);
        launched(w, Vec3::ZERO, shield).0.fighters[1].action
    };
    let floor = (0..90)
        .find(|n| {
            let mut w = World::at(dreamland_fight::stage::Arena::ring(9.0), T2);
            w.fighters[1].pos = Vec3::new(0.0, 6.0, -4.0);
            w.fighters[1].grounded = false;
            w.fighters[1].action = Action::Hurt { frames: 60, tumble: true };
            run(&mut w, n + 1, |_| [NONE, NONE]);
            w.fighters[1].grounded
        })
        .unwrap();
    assert!(floor > 24, "{floor}");
    assert_eq!(fall(&|_| false), Action::Down);
    assert!(matches!(fall(&|i| i + 5 == floor), Action::Tech { .. }));
    // Too early, and pressed again: that second press is no help.
    assert_eq!(fall(&|i| i + 24 == floor || i + 5 == floor), Action::Down);
}

#[test]
fn a_wall_can_be_teched() {
    let arena = dreamland_fight::stage::Arena::ring(6.0);
    for tech in [false, true] {
        let mut w = World::at(arena.clone(), T2);
        w.fighters[1].pos = Vec3::new(0.0, 1.5, -3.0);
        let (w, ev) = launched(w, Vec3::new(0.0, 0.1, -0.3), |i| tech && i == 4);
        let caught = ev.iter().any(|e| {
            matches!(
                e,
                Event::Fighter {
                    who: 1,
                    cue: dreamland_fight::fighter::Cue::Tech
                }
            )
        });
        assert_eq!(caught, tech);
        if tech {
            assert!(w.fighters[1].knock == Vec3::ZERO && !w.fighters[1].grounded);
        }
    }
}

/// Head over heels along the floor: something always touches it, and nothing goes under it.
#[test]
fn a_roll_stays_on_the_floor() {
    for way in [1.0, -1.0] {
        for tech in [false, true] {
            let mut w = World::new(T2);
            w.fighters[1].pos = Vec3::new(0.0, 0.0, 8.0);
            let dir = w.fighters[0].facing * way;
            w.fighters[0].set(if tech { Action::Tech { dir } } else { Action::Roll { dir } });
            let from = w.fighters[0].pos;
            for i in 0..30 {
                w.step([NONE, NONE]);
                let f = &w.fighters[0];
                let low = f
                    .body
                    .hurtboxes(f.kind, f.pos)
                    .map(|s| s.a.y.min(s.b.y) - s.half.min_element())
                    .fold(f32::MAX, f32::min);
                assert!((-0.13..0.08).contains(&low), "{way} {tech} frame {i}: {low}");
            }
            let far = flat(w.fighters[0].pos - from).dot(dir);
            assert!(far > 2.4, "{far}");
        }
    }
}

#[test]
fn a_shield_stops_a_run() {
    let slid = |shield: bool| {
        let mut w = World::new(T2);
        w.fighters[0].pos = Vec3::new(0.0, 0.0, -6.0);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 9.0);
        let to = Input::new(flat(w.fighters[1].pos - w.fighters[0].pos).normalize(), Vec2::ZERO, 0);
        run(&mut w, 30, |_| [to, NONE]);
        assert_eq!(w.fighters[0].action, Action::Run);
        let at = w.fighters[0].pos;
        run(&mut w, 25, |_| [press(if shield { b::SHIELD } else { 0 }), NONE]);
        assert!(flat(w.fighters[0].vel).length() < 1e-4 || !shield);
        flat(w.fighters[0].pos - at).length()
    };
    assert!(slid(true) < 0.42, "{}", slid(true));
    assert!(slid(true) < slid(false) * 0.5, "{} {}", slid(true), slid(false));
}

/// Shield with the stick held back turns him round on the spot.
#[test]
fn a_shield_out_of_a_run_faces_the_way_the_stick_is_held() {
    for wait in 0..4 {
        let mut w = World::new(T2);
        w.fighters[0].pos = Vec3::new(0.0, 0.0, 0.0);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 6.0);
        let to = flat(w.fighters[1].pos - w.fighters[0].pos).normalize();
        run(&mut w, 25, |_| [Input::new(-to, Vec2::ZERO, 0), NONE]);
        run(&mut w, wait, |_| [Input::new(to, Vec2::ZERO, 0), NONE]);
        run(&mut w, 10, |_| [Input::new(to, Vec2::ZERO, b::SHIELD), NONE]);
        let f = &w.fighters[0];
        assert_eq!(f.action, Action::Shield, "{wait}");
        assert!(
            f.facing.dot(to) > 0.9 && flat(f.vel).length() < 1e-3,
            "{wait} {:?} {:?}",
            f.facing,
            f.vel
        );
    }
}

#[test]
fn jumping_after_a_shield_pivot_needs_a_new_press_to_wavedash() {
    for steps in [5, 15] {
        let mut pivot = World::new(T2);
        let back = -pivot.line;
        run(&mut pivot, steps, |_| [Input::new(-back, Vec2::ZERO, 0), NONE]);
        pivot.step([Input::new(back, Vec2::ZERO, b::SHIELD), NONE]);
        assert_eq!((pivot.fighters[0].action, pivot.fighters[0].facing), (Action::Shield, back));

        for held in [0, b::SHIELD] {
            for dodge in [false, true] {
                let mut w = pivot.clone();
                w.step([press(held | b::JUMP), NONE]);
                let squat = w.fighters[0].stats().jump_squat;
                for frame in 1..=squat + 1 {
                    let buttons = if dodge && frame == squat {
                        if held == 0 { b::SHIELD } else { held | b::RESHIELD }
                    } else {
                        held
                    };
                    w.step([Input::new(back, Vec2::ZERO, buttons), NONE]);
                }
                let f = &w.fighters[0];
                if dodge {
                    assert_eq!(f.action, Action::Land { lag: 10 });
                    assert!(flat(f.vel).dot(back) > 0.0);
                } else {
                    assert_eq!(f.action, Action::Air);
                    assert!(f.vel.y > 0.0);
                }
            }
        }
    }
}

#[test]
fn attack_out_of_a_shield_is_a_grab() {
    // Standing, and out of a run that the shield stops.
    for run_up in [0, 8] {
        for button in [b::ATTACK, b::GRAB] {
            let mut w = close(T2);
            let gap = w.fighters[1].pos - w.fighters[0].pos;
            w.fighters[1].pos = w.fighters[0].pos + gap.normalize() * if run_up > 0 { 3.0 } else { 1.0 };
            let to = Input::new(flat(gap).normalize(), Vec2::ZERO, 0);
            let mut ev = vec![];
            for i in 0..run_up + 30 {
                let p = match i {
                    _ if i < run_up => to,
                    _ if i == run_up + 1 => press(b::SHIELD | button),
                    _ => press(b::SHIELD),
                };
                w.step([p, NONE]);
                ev.extend(w.events.iter().copied());
            }
            let grabbed = ev.iter().any(|e| matches!(e, Event::Grab { by: 0, .. }));
            assert!(grabbed && !hit(&ev, 1), "{run_up}: {ev:?}");
        }
    }
}

#[test]
fn a_dash_attack_digs_in() {
    for kind in [Kind::Third, Kind::Robot] {
        // Nobody in the way: it lunges about a body's length, and stands before it is over.
        let mut w = close([kind, Kind::Robot]);
        w.fighters[0].pos = Vec3::new(0.0, 0.0, 6.0);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, -6.0);
        let to = Input::new(Vec2::NEG_Y, Vec2::ZERO, 0);
        let mut start = None;
        for i in 0..60 {
            w.step([if i < 4 { to } else { press(if i == 4 { b::ATTACK } else { 0 }) }, NONE]);
            let f = &w.fighters[0];
            if matches!(f.action, Action::Attack { m: Move::DashAttack, .. }) {
                start.get_or_insert(f.pos.z);
                assert!(
                    f.frame < 24 || flat(f.vel).length() < 1e-4,
                    "{kind:?} still slides on frame {}",
                    f.frame
                );
            }
        }
        let far = start.expect("a dash attack") - w.fighters[0].pos.z;
        assert!((1.2..2.4).contains(&far), "{kind:?} went {far} m");
    }
}

#[test]
fn knockback_grows_with_damage() {
    let launch = |p: f32| {
        let mut w = close(T2);
        w.fighters[1].percent = p;
        let smash = Input::new(Vec2::ZERO, Vec2::X, 0);
        run(&mut w, 40, |i| [if i == 0 { smash } else { NONE }, NONE])
            .iter()
            .find_map(|e| if let Event::Hit { knock, .. } = e { Some(*knock) } else { None })
            .expect("smash should land")
    };
    assert!(launch(100.0) > launch(0.0) * 2.0);
}

#[test]
fn smash_at_high_percent_takes_a_stock() {
    let mut w = close([Kind::Third, Kind::Robot]);
    w.fighters[1].percent = 160.0;
    let smash = Input::new(Vec2::ZERO, Vec2::X, 0);
    let ev = run(&mut w, 240, |i| [if i == 0 { smash } else { NONE }, NONE]);
    assert!(ev.iter().any(|e| matches!(e, Event::Ko { who: 1, .. })));
    assert_eq!(w.fighters[1].stocks, 2);
}

#[test]
fn short_hop_is_lower_than_full_hop() {
    let top = |hold: usize| {
        let mut w = World::new(T2);
        let mut y = 0f32;
        for i in 0..40 {
            w.step([press(if i < hold { b::JUMP } else { 0 }), NONE]);
            y = y.max(w.fighters[0].pos.y);
        }
        y
    };
    let (short, full) = (top(2), top(10));
    assert!(short > 0.8 && full > short * 1.8, "{short} {full}");
}

/// How far a wavedash goes with the stick held like this and the dodge on tick `at`, and how fast on
/// each tick once it is on the floor.
fn wavedash(kind: Kind, side: f32, up: f32, at: usize) -> (f32, Vec<f32>) {
    let mut w = World::new([kind, Kind::Third]);
    // Out of each other's way.
    w.fighters[0].pos = Vec3::new(0.0, 0.0, 0.0);
    w.fighters[1].pos = Vec3::new(0.0, 0.0, -Arena::floating().radius + 0.5);
    let start = w.fighters[0].pos;
    let stick = w.line * side + dreamland_fight::world::up(w.line) * up;
    let (mut speeds, mut lag) = (vec![], false);
    for i in 0..70 {
        let buttons = if i < 2 { b::JUMP } else { 0 } | if i == at { b::SHIELD } else { 0 };
        let stick = if (at..at + 4).contains(&i) { stick } else { Vec2::ZERO };
        w.step([toward(stick.x, stick.y, buttons), NONE]);
        lag |= matches!(w.fighters[0].action, Action::Land { lag: 10 });
        if lag {
            speeds.push(flat(w.fighters[0].vel).length());
        }
    }
    assert!(lag && w.fighters[0].grounded, "{kind:?}: dodge on {at} should land");
    (flat(w.fighters[0].pos - start).dot(w.line), speeds)
}

const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The flyer takes off instead of jumping.
fn jumpers() -> impl Iterator<Item = Kind> {
    Kind::ALL.into_iter().filter(|k| *k != Kind::Flyer)
}

#[test]
fn a_wavedash_goes_as_far_as_the_stick_says() {
    for kind in jumpers() {
        for at in [5, 6, 7] {
            let low = wavedash(kind, DIAGONAL, -DIAGONAL, at);
            let level = wavedash(kind, 1.0, 0.0, at);
            println!("{kind:?} on {at}: diagonal {} straight {}", low.0, level.0);
            assert_eq!(wavedash(kind, 0.6, 0.0, at), level);
            assert_eq!(wavedash(kind, DIAGONAL * 0.6, -DIAGONAL, at), low);
            assert_eq!(wavedash(kind, 53.0 / 80.0, 0.0, at), level);
            assert_eq!(wavedash(kind, 51.0 / 80.0, -30.0 / 80.0, at), low);
            assert!(low.0 > 1.0, "{kind:?} on {at}: {}", low.0);
            assert!(
                low.0 * 1.2 < level.0 && level.0 < 4.6,
                "{kind:?} on {at}: {} and {}",
                low.0,
                level.0
            );
            // It runs out evenly, without a jolt when the landing is over.
            let steps: Vec<f32> = low.1.windows(2).map(|p| p[0] - p[1]).collect();
            assert!(steps.iter().all(|d| (-1e-5..0.02).contains(d)), "{kind:?} on {at}: {steps:?}");
        }
    }
}

/// Early in the crouch or just as it ends, it is the same wavedash on the same tick.
#[test]
fn a_dodge_one_frame_early_is_a_perfect_wavedash() {
    for kind in jumpers() {
        let first = (2..20).find(|at| {
            let mut w = World::new([kind, Kind::Third]);
            (0..=*at).for_each(|i| w.step([press(if i < 2 { b::JUMP } else { 0 }), NONE]));
            !w.fighters[0].grounded
        });
        let first = first.expect("he jumps");
        let perfect = wavedash(kind, 1.0, 0.0, first);
        assert_eq!(wavedash(kind, 1.0, 0.0, first - 1), perfect, "{kind:?}");
    }
}

#[test]
fn another_shield_key_dodges_while_the_first_is_held() {
    let dodges = |again: u8| {
        let mut w = World::new(T2);
        (0..30).any(|i| {
            let buttons = match i {
                12..16 => b::SHIELD | b::JUMP,
                24 => b::SHIELD | again,
                _ => b::SHIELD,
            };
            w.step([press(buttons), NONE]);
            matches!(w.fighters[0].action, Action::AirDodge { .. })
        })
    };
    assert!(dodges(b::RESHIELD) && !dodges(0));
}

#[test]
fn an_up_smash_hits_whoever_stands_right_in_front() {
    for foe in Kind::ALL {
        for gap in [0.5, 0.8, 1.0, 1.4] {
            let mut w = World::new([Kind::Third, foe]);
            let line = w.line;
            for (f, side) in w.fighters.iter_mut().zip([0.0, 1.0]) {
                f.pos = Vec3::new(line.x, 0.0, line.y) * gap * side;
                f.facing = line * (1.0 - 2.0 * side);
            }
            let hit = (0..20).any(|i| {
                w.step([Input::new(Vec2::ZERO, if i < 2 { Vec2::Y } else { Vec2::ZERO }, 0), NONE]);
                w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. }))
            });
            assert_eq!(hit, gap < 1.2, "{foe:?} at {gap}");
        }
    }
}

/// Nothing to press for it: a landing is as short as it gets.
#[test]
fn shield_does_nothing_for_a_landing() {
    let lag = |shield: bool| {
        let mut w = World::new(T2);
        let mut found = 0;
        for i in 0..60 {
            let mut btn = if i < 2 { b::JUMP } else { 0 };
            if i == 14 {
                btn |= b::ATTACK | b::DOWN; // down air
            }
            let f = &w.fighters[0];
            if shield && i > 14 && f.vel.y < 0.0 && f.pos.y < 0.6 {
                btn |= b::SHIELD;
            }
            w.step([press(btn), NONE]);
            if let Action::Land { lag } = w.fighters[0].action {
                found = found.max(lag);
            }
        }
        found
    };
    assert_eq!((lag(false), lag(true)), (11, 11));
}

#[test]
fn flying_climbs_and_gives_out_before_a_blackout() {
    let mut w = World::new(T2);
    let mut top = 0f32;
    let mut out = None;
    for i in 0..600 {
        let down = if w.fighters[0].pos.y > 12.0 { b::DOWN } else { 0 };
        w.step([press(b::JUMP | down), NONE]);
        top = top.max(w.fighters[0].pos.y);
        if w.fighters[0].energy < 4.0 && w.fighters[0].action != Action::Fly {
            out.get_or_insert(i);
        }
        assert!(!matches!(w.fighters[0].action, Action::Blackout { .. }));
    }
    assert!(top > 6.0, "only reached {top}");
    assert!(out.expect("should run out") > 240);
    // A special he cannot pay for is another matter.
    w.fighters[0].energy = 3.0;
    w.step([press(b::SPECIAL), NONE]);
    w.step([NONE; 2]);
    assert!(matches!(w.fighters[0].action, Action::Blackout { over: false }));
}

#[test]
fn too_much_energy_also_blacks_out() {
    let mut w = close(T2);
    w.fighters[0].energy = 97.0;
    let ev = run(&mut w, 60, |i| [press(if i % 2 == 0 { b::ATTACK } else { 0 }), NONE]);
    assert!(ev.iter().any(|e| matches!(
        e,
        Event::Fighter {
            who: 0,
            cue: Cue::Blackout { over: true }
        }
    )));
}

#[test]
fn discharge_vents_energy() {
    let mut w = close(T2);
    w.fighters[0].energy = 90.0;
    let ev = run(&mut w, 40, |i| [press(if i == 0 { b::SPECIAL | b::DOWN } else { 0 }), NONE]);
    assert!(w.fighters[0].energy <= START_ENERGY);
    assert!(hit(&ev, 1));
}

#[test]
fn falling_at_the_edge_grabs_the_ledge_and_climbs() {
    let mut w = World::new(T2);
    let f = &mut w.fighters[0];
    f.pos = Vec3::new(0.0, 0.2, Arena::floating().radius + 1.8);
    f.grounded = false;
    f.action = Action::Air;
    let mut hung = false;
    for _ in 0..120 {
        w.step([toward(0.0, -1.0, 0), NONE]);
        hung |= w.fighters[0].action == Action::Ledge;
    }
    assert!(hung);
    assert!(w.fighters[0].grounded && w.fighters[0].pos.y == 0.0);
}

fn assert_replay(r: &Replay, expected: &World) {
    let back = Replay::from_bytes(&r.to_bytes()).unwrap();
    assert_eq!(&back, r);
    assert_eq!(&back.play(|_| {}), expected);
}

fn bots(kinds: [Kind; 2], seed: u32, limit: usize) -> (World, Replay) {
    let mut w = World::new(kinds);
    let mut a = Bot::new(Level::Hard, seed);
    let mut c = Bot::new(Level::Normal, seed.wrapping_mul(7919));
    let mut r = Replay::new(Arena::floating(), kinds);
    while w.winner.is_none() && r.frames.len() < limit {
        let i = [a.act(&w, 0), c.act(&w, 1)];
        w.step(i);
        r.frames.push(i);
        assert!(w.finite());
    }
    (w, r)
}

#[test]
fn bots_finish_matches() {
    let mut done = 0;
    let mut wins = [0; 2];
    for seed in 1..=24 {
        let foe = if seed % 2 == 0 { Kind::Flyer } else { Kind::Robot };
        let (w, r) = bots([Kind::Third, foe], seed, 60 * 60 * 8);
        if let Some(x) = w.winner {
            done += 1;
            wins[x] += 1;
        }
        assert_replay(&r, &w);
        if seed <= 6 {
            println!(
                "seed {seed}: {:.0}s, winner {:?}, dealt {:.0}/{:.0}",
                r.frames.len() as f32 / 60.0,
                w.winner,
                w.fighters[0].damage_dealt,
                w.fighters[1].damage_dealt
            );
        }
    }
    println!("finished {done}/24, wins {wins:?}");
    assert!(done >= 20, "only {done} of 24 matches finished");
}

#[test]
fn robots_cannot_grab() {
    for kind in [Kind::Robot, Kind::Flyer] {
        let mut w = close([Kind::Third, kind]);
        let ev = run(&mut w, 60, |i| [press(b::SHIELD), press(if i % 2 == 0 { b::GRAB } else { 0 })]);
        assert!(!ev.iter().any(|e| matches!(e, Event::Grab { .. })));
    }
}

#[test]
fn the_flyer_has_to_come_down_and_rest() {
    let mut w = World::new([Kind::Third, Kind::Flyer]);
    let f = Kind::Flyer.stats().flight.unwrap();
    w.fighters[0].pos.x = 8.0;
    for _ in 0..f.time - 2 {
        w.step([NONE, press(b::DOWN)]); // not before it must, even when it tries to
        assert!(!w.fighters[1].grounded && w.fighters[1].pos.y > 0.2);
    }
    let mut down = 0;
    for i in 0..f.rest as usize + 60 {
        // Jumping does not get it flying early.
        w.step([NONE, press(if i % 30 < 3 { b::JUMP } else { 0 })]);
        down += u32::from(w.fighters[1].grounded);
        assert!(!w.fighters[1].spent || w.fighters[1].action != Action::Fly);
    }
    assert!(down > u32::from(f.rest) / 3, "{down} of {}", f.rest);
    run(&mut w, 400, |_| [NONE; 2]);
    assert!(w.fighters[1].lift < 100.0 || !w.fighters[1].spent);
}

#[test]
fn a_worn_out_flyer_fights_on_foot() {
    let mut w = close([Kind::Third, Kind::Flyer]);
    let f = &mut w.fighters[1];
    (f.spent, f.lift, f.grounded, f.action) = (true, 0.0, true, Action::Idle);
    let ev = run(&mut w, 30, |i| [NONE, press(if i == 2 { b::ATTACK } else { 0 })]);
    assert!(hit(&ev, 0) && w.fighters[1].grounded);
}

#[test]
fn a_double_jump_turns_once_in_the_direction_of_travel() {
    for way in [-1.0, 0.0, 1.0] {
        let mut w = World::new(T2);
        let ahead = w.fighters[0].facing;
        run(&mut w, 15, |i| [if i < 10 { press(b::JUMP) } else { NONE }, NONE]);
        assert_eq!(w.fighters[0].body.spin.1, Vec3::ZERO);
        w.step([Input::new(ahead * way, Vec2::ZERO, b::JUMP), NONE]);
        run(&mut w, 11, |_| [NONE; 2]);
        let spin = w.fighters[0].body.spin.1.x;
        let half = if way < 0.0 { -std::f32::consts::PI } else { std::f32::consts::PI };
        assert!((spin - half).abs() < 0.01);
        run(&mut w, 11, |_| [NONE; 2]);
        assert_eq!(w.fighters[0].body.spin.1, Vec3::ZERO);
    }
}

#[test]
fn a_double_jump_reaches_the_flyer_at_its_ceiling() {
    for kind in [Kind::Third, Kind::Robot] {
        let mut start = open([kind, Kind::Flyer]);
        start.fighters[0].pos = Vec3::new(0.0, 0.0, 0.4);
        start.fighters[1].pos = Vec3::new(0.0, 3.0, 0.0);
        // It climbs as high as it can.
        run(&mut start, 120, |_| [NONE, press(b::JUMP)]);
        let tries = |second: usize| {
            (second + 2..second + 40)
                .filter(|swing| {
                    let mut w = start.clone();
                    let ev = run(&mut w, 90, |i| {
                        let me = match i {
                            0..10 => press(b::JUMP),
                            _ if i == second => press(b::JUMP),
                            _ if i == *swing => Input::new(Vec2::ZERO, Vec2::Y, 0),
                            _ => NONE,
                        };
                        [me, press(b::JUMP)]
                    });
                    hit(&ev, 1)
                })
                .count()
        };
        let good: Vec<_> = (12..34).step_by(4).map(tries).collect();
        println!("{kind:?} {good:?}");
        // Not only with perfect timing.
        assert!(good.iter().filter(|n| **n >= 5).count() >= 4, "{kind:?} {good:?}");
    }
}

#[test]
fn electricity_costs_and_never_refunds() {
    for m in [
        Move::Jab3,
        Move::ForwardSmash,
        Move::Fair,
        Move::Dair,
        Move::Rush,
        Move::Rise,
        Move::SkySpin,
        Move::SkyLance,
        Move::SkyArc,
        Move::SkyDrop,
    ] {
        assert!(data::move_data(Kind::Third, m).unwrap().energy > 0.0, "{m:?}");
    }
    let mut w = close(T2);
    let ev = run(&mut w, 60, |i| {
        [if i == 0 { Input::new(Vec2::ZERO, Vec2::X, 0) } else { NONE }, NONE]
    });
    assert!(hit(&ev, 1) && w.fighters[0].energy < START_ENERGY);
}

#[test]
fn letting_go_hovers_and_down_drops() {
    let mut w = World::new(T2);
    let f = &mut w.fighters[0];
    (f.pos.y, f.grounded, f.action) = (5.0, false, Action::Fly);
    run(&mut w, 30, |_| [NONE; 2]);
    assert!(w.fighters[0].action == Action::Fly && (w.fighters[0].pos.y - 5.0).abs() < 0.1);
    w.step([press(b::DOWN), NONE]);
    assert_eq!(w.fighters[0].action, Action::Air);
}

#[test]
fn the_flyer_dives_into_its_target() {
    let mut w = World::new([Kind::Third, Kind::Flyer]);
    w.fighters[1].pos = Vec3::new(0.0, 2.0, 0.0);
    let ev = run(&mut w, 60, |i| [NONE, if i == 0 { toward(0.0, 1.0, b::SPECIAL) } else { NONE }]);
    assert!(hit(&ev, 0));
}

#[test]
fn in_the_yard_nobody_falls_out_and_damage_ends_it() {
    let mut w = World::at(Arena::ring(10.5), [Kind::Third, Kind::Robot]);
    w.fighters[0].pos = Vec3::new(0.0, 0.0, 0.6);
    w.fighters[1].pos = Vec3::new(0.0, 0.0, -0.6);
    w.fighters[1].percent = 95.0;
    w.fighters[1].stocks = 1;
    let smash = Input::new(Vec2::ZERO, Vec2::X, 0);
    for i in 0..400 {
        w.step([if i == 0 { smash } else { NONE }, NONE]);
        for f in &w.fighters {
            assert!(Vec2::new(f.pos.x, f.pos.z).length() <= 10.5 + 0.01);
        }
    }
    assert_eq!(w.winner, Some(0));
}

#[test]
fn a_good_player_beats_the_easy_flyer_in_the_yard() {
    let mut wins = 0;
    for seed in 1..=20 {
        let mut w = World::at(Arena::ring(10.5), [Kind::Third, Kind::Flyer]);
        let mut p = [Bot::new(Level::Hard, seed), Bot::new(Level::Easy, seed * 7 + 1)];
        for _ in 0..60 * 180 {
            let i = [p[0].act(&w, 0), p[1].act(&w, 1)];
            w.step(i);
            if w.winner.is_some() {
                break;
            }
        }
        wins += u32::from(w.winner == Some(0));
    }
    println!("beat the easy flyer {wins}/20");
    assert!(wins >= 14);
}

#[test]
fn electric_hits_freeze_for_longer() {
    let lag = |m: Move| {
        let mut w = close([Kind::Third, Kind::Robot]);
        w.fighters[0].set(Action::Attack { m, air: false });
        run(&mut w, 30, |_| [Input::default(); 2])
            .iter()
            .find_map(|e| {
                if let Event::Hit { damage, lag, .. } = e {
                    Some((*damage, *lag))
                } else {
                    None
                }
            })
            .expect("it should land")
    };
    let (plain, electric) = (lag(Move::ForwardTilt), lag(Move::Jab3));
    assert_eq!(plain.1, (plain.0 / 3.0 + 3.0) as u16);
    assert_eq!(electric.1, ((electric.0 / 3.0 + 3.0) * 1.5) as u16);
}

#[test]
fn crouching_softens_a_launch() {
    let launch = |down: u8| {
        let mut w = close([Kind::Third, Kind::Third]);
        run(&mut w, 10, |_| [Input::default(), press(down)]);
        w.fighters[1].percent = 40.0;
        w.fighters[0].set(Action::Attack {
            m: Move::DownTilt,
            air: false,
        });
        run(&mut w, 30, |_| [Input::default(), press(down)])
            .iter()
            .find_map(|e| if let Event::Hit { knock, .. } = e { Some(*knock) } else { None })
            .expect("it should land")
    };
    let (standing, crouched) = (launch(0), launch(button::DOWN));
    assert!((crouched / standing - 2.0 / 3.0).abs() < 0.01, "{crouched} of {standing}");
}

#[test]
fn a_victim_can_nudge_itself_during_the_freeze() {
    let mut w = close([Kind::Third, Kind::Robot]);
    w.fighters[0].set(Action::Attack {
        m: Move::ForwardSmash,
        air: false,
    });
    while w.fighters[1].hitlag == 0 {
        w.step([Input::default(); 2]);
    }
    let before = w.fighters[1].pos;
    w.step([Input::default(), toward(0.0, -1.0, 0)]);
    let once = w.fighters[1].pos;
    w.step([Input::default(), toward(0.0, -1.0, 0)]);
    assert!(once.z < before.z - 0.2);
    assert_eq!(once, w.fighters[1].pos, "holding the stick does not keep pushing");
}

#[test]
fn a_kick_hits_where_the_foot_is() {
    let mut w = World::new(T2);
    let f = &mut w.fighters[0];
    f.action = Action::Attack {
        m: Move::ForwardTilt,
        air: false,
    };
    for _ in 0..7 {
        w.step([NONE; 2]);
    }
    let f = &w.fighters[0];
    let hits: Vec<_> = World::live_hits(f).collect();
    assert_eq!(hits.len(), 1);
    let (foot, _) = f.body.spot(data::Spot::On(skeleton::Bone::FootR), f.pos, false);
    assert!(hits[0].now[1].distance(foot) < 1e-4);
    // Well out in front, and moving since the last frame.
    assert!((foot - f.pos).dot(Vec3::NEG_Z) > 0.7, "{foot}");
    assert!(hits[0].was[1].distance(hits[0].now[1]) > 1e-3);
}

#[test]
fn hurtboxes_stretch_with_the_body_and_hitboxes_do_not() {
    let mut w = World::new([Kind::Third, Kind::Robot]);
    let widest = |w: &World, i: usize| {
        let f = &w.fighters[i];
        f.body.hurtboxes(f.kind, f.pos).map(|h| h.half.max_element()).fold(0.0, f32::max)
    };
    let before = widest(&w, 1);
    // A robot gives when it lands.
    w.fighters[1].action = Action::Land { lag: 20 };
    let mut most: f32 = 0.0;
    for _ in 0..10 {
        w.step([NONE; 2]);
        most = most.max(widest(&w, 1));
    }
    assert!(most > before * 1.02, "{before} {most}");
    // The big straight swells the fist, and what can be hit with it, but the move keeps its size.
    w.fighters[0].action = Action::Attack {
        m: Move::ForwardSmash,
        air: false,
    };
    w.fighters[0].frame = 0;
    for _ in 0..16 {
        w.step([NONE; 2]);
    }
    let f = &w.fighters[0];
    assert!(f.body.spot(data::Spot::On(skeleton::Bone::HandR), f.pos, false).1 > 1.2);
    let d = f.move_data().unwrap().1;
    assert!(World::live_hits(f).all(|l| d.hits.iter().any(|h| h.radius == l.hit.radius)));
}

#[test]
fn every_box_is_on_a_bone_the_fighter_has() {
    for kind in Kind::ALL {
        let f = Fighter::new(kind, Vec3::ZERO, Vec2::NEG_Y);
        for h in data::hurtboxes(kind) {
            // Bones it lacks stay at its feet.
            assert!(
                f.body.spot(h.a, f.pos, false).0.y > 0.02 && f.body.spot(h.b, f.pos, false).0.y > 0.02,
                "{h:?}"
            );
        }
    }
}

/// Frames in the air for a full jump, pressing down at the top or not.
fn jump(kind: Kind, fast: bool, attack: bool) -> u32 {
    let mut w = open([kind, Kind::Third]);
    let (mut air, mut down) = (0, false);
    for i in 0..90 {
        let f = &w.fighters[0];
        let mut btn = if i < 12 { b::JUMP } else { 0 };
        if attack && i == 14 {
            btn |= b::ATTACK;
        }
        if fast && !down && !f.grounded && f.vel.y < 0.0 {
            btn |= b::DOWN;
            down = true;
        }
        w.step([press(btn), NONE]);
        air += u32::from(!w.fighters[0].grounded);
    }
    air
}

#[test]
fn nobody_floats() {
    for kind in [Kind::Third, Kind::Robot] {
        let (slow, fast) = (jump(kind, false, false), jump(kind, true, false));
        // Falcon's full jump in Melee, by its gravity and speed, would be some 48.
        assert!(slow <= 42, "{kind:?} hangs for {slow} frames");
        assert!(fast + 6 <= slow, "{kind:?} {fast} {slow}");
        // Falling fast in the middle of an attack works just as well.
        assert!(jump(kind, true, true) <= fast + 1);
    }
    // The flyer hovers, but not when it has been hit.
    let mut w = World::new([Kind::Third, Kind::Flyer]);
    let f = &mut w.fighters[1];
    f.pos.y = 5.0;
    f.grounded = false;
    f.hurt(1.0, 80.0, 0.0, 0.0, Vec2::X);
    f.action = Action::Hurt { frames: 90, tumble: false };
    let mut n = 0;
    while !w.fighters[1].grounded && n < 90 {
        w.step([NONE; 2]);
        n += 1;
    }
    assert!(n < 35, "{n}");
}

#[test]
fn a_run_has_weight() {
    let mut w = World::new(T2);
    // Along the line, with room both ways.
    w.fighters[1].pos = Vec3::new(9.5, 0.0, 0.0);
    w.fighters[0].pos = Vec3::new(-6.0, 0.0, 0.0);
    w.line = Vec2::X;
    let v = |w: &World| w.fighters[0].vel.x;
    run(&mut w, 25, |_| [toward(1.0, 0.0, 0), NONE]);
    assert_eq!(w.fighters[0].action, Action::Run);
    let top = v(&w);
    assert!(top > 0.95 * w.fighters[0].stats().run);
    // Turning back slides first, then comes round.
    let mut slid = 0;
    let mut back = None;
    for i in 0..40 {
        w.step([toward(-1.0, 0.0, 0), NONE]);
        slid += u32::from(v(&w) > 0.0);
        if v(&w) < -0.7 * top {
            back.get_or_insert(i);
        }
    }
    assert!((6..16).contains(&slid), "{slid}");
    assert!(back.is_some_and(|b| b < 26), "{back:?}");
    // A dash dance is much quicker than that.
    let mut w = World::new(T2);
    w.fighters[1].pos = Vec3::new(9.0, 0.0, 0.0);
    w.fighters[0].pos = Vec3::ZERO;
    w.line = Vec2::X;
    run(&mut w, 9, |_| [toward(1.0, 0.0, 0), NONE]);
    run(&mut w, 3, |_| [toward(-1.0, 0.0, 0), NONE]);
    assert!(v(&w) < -0.8 * top);
}

#[test]
fn the_rise_carries_its_target_to_the_burst() {
    for foe in Kind::ALL {
        for (percent, stick) in [(0.0, Vec2::ZERO), (60.0, Vec2::ZERO), (100.0, Vec2::NEG_Y), (30.0, Vec2::NEG_Y)] {
            let mut w = close([Kind::Third, foe]);
            w.fighters[1].percent = percent;
            let ev = run(&mut w, 60, |i| {
                let b = if i < 3 { b::JUMP | b::SPECIAL } else { 0 };
                [Input::new(stick, Vec2::ZERO, b), NONE]
            });
            let n = ev.iter().filter(|e| matches!(e, Event::Hit { by: 0, .. })).count();
            assert_eq!(n, 3, "{foe:?} at {percent}, {stick}: {ev:?}");
            assert!(w.fighters[0].percent == 0.0);
        }
    }
}

#[test]
fn attacks_out_of_flight_are_electric_and_flight_goes_on() {
    for (stick, c, buttons, want) in [
        (Vec2::ZERO, Vec2::ZERO, 0, Move::SkySpin),
        (Vec2::NEG_Y, Vec2::ZERO, 0, Move::SkyLance),
        (Vec2::ZERO, Vec2::Y, b::TILT, Move::SkyArc),
        (Vec2::ZERO, Vec2::ZERO, b::DOWN, Move::SkyDrop),
    ] {
        let mut w = open(T2);
        let f = &mut w.fighters[0];
        f.pos.y = if buttons & b::DOWN != 0 { 19.0 } else { 10.0 };
        f.grounded = false;
        f.action = Action::Fly;
        w.step([Input::new(stick, c, b::JUMP | b::ATTACK | buttons), NONE]);
        assert!(matches!(w.fighters[0].action, Action::Attack { m, .. } if m == want), "{want:?}");
        assert!(data::move_data(Kind::Third, want).unwrap().hits.iter().all(|h| h.electric));
        run(&mut w, 60, |_| [press(b::JUMP), NONE]);
        assert_eq!(w.fighters[0].action, Action::Fly, "{want:?}");
    }
}

#[test]
fn nobody_turns_by_himself() {
    let mut w = close(T2);
    w.fighters[0].facing = Vec2::Y;
    let ev = run(&mut w, 60, |i| [press(if i == 30 { b::ATTACK } else { 0 }), NONE]);
    assert!(!hit(&ev, 1) && w.fighters[0].facing == Vec2::Y);
    // The stick does, a little of it on the spot, and a smash goes to the side it is meant for.
    let to = w.side(flat(w.fighters[1].pos - w.fighters[0].pos));
    let ev = run(&mut w, 40, |i| {
        [Input::new(Vec2::ZERO, if i == 0 { to } else { Vec2::ZERO }, 0), NONE]
    });
    assert!(hit(&ev, 1));
}

#[test]
fn every_fighter_can_finish_every_attack() {
    for kind in Kind::ALL {
        // Moves borrowed from another fighter, who may have borrowed them too.
        for m in [
            Move::Jab1,
            Move::Jab2,
            Move::Jab3,
            Move::DashAttack,
            Move::UpSmash,
            Move::DownSmash,
            Move::Fair,
        ] {
            assert!(move_data(kind, m).is_some(), "{kind:?} has no {m:?}");
        }
        // Mash attack at nobody: no swing may go on for ever.
        let mut w = close([kind, Kind::Third]);
        w.fighters[1].pos.z = -9.0;
        let mut longest = 0;
        run(&mut w, 240, |i| [press(if i % 4 == 0 { b::ATTACK } else { 0 }), NONE]);
        for i in 0..200 {
            w.step([press(if i % 4 == 0 { b::ATTACK } else { 0 }), NONE]);
            longest = longest.max(w.fighters[0].frame);
        }
        assert!(longest < 70, "{kind:?} was stuck for {longest} frames");
    }
}

#[test]
fn being_hit_never_blacks_out() {
    let mut w = close([Kind::Robot, Kind::Third]);
    w.fighters[1].energy = 3.0;
    let ev = run(&mut w, 60, |i| [press(if i == 0 { b::ATTACK } else { 0 }), NONE]);
    assert!(hit(&ev, 1));
    assert!(w.fighters[1].energy >= 1.0);
    assert!(!ev.iter().any(|e| matches!(
        e,
        Event::Fighter {
            who: 1,
            cue: Cue::Blackout { .. }
        }
    )));
}

#[test]
fn a_jump_at_the_edge_is_a_jump() {
    let mut w = level(World::new(T2));
    w.fighters[1].pos = Vec3::ZERO;
    let edge = Arena::floating().radius;
    w.fighters[0].pos = Vec3::new(edge - 2.5, 0.0, 0.0);
    let mut jumped = false;
    let mut squat = false;
    for _ in 0..80 {
        let near = w.fighters[0].pos.x > edge - 0.3;
        w.step([toward(1.0, 0.0, if near { b::JUMP } else { 0 }), NONE]);
        squat |= matches!(w.fighters[0].action, Action::JumpSquat { .. });
        jumped |= squat && w.fighters[0].vel.y > 0.1;
        if w.fighters[0].pos.y < -0.2 {
            break;
        }
    }
    assert!(squat && jumped, "the jump was lost over the edge");
}

#[test]
fn nobody_stands_on_air() {
    let mut w = level(World::new(T2));
    w.fighters[0].pos = Vec3::new(Arena::floating().radius + 0.6, 0.0, 0.0);
    w.fighters[1].pos = Vec3::ZERO;
    w.fighters[0].grounded = true;
    run(&mut w, 40, |_| [NONE; 2]);
    assert!(w.fighters[0].pos.y < -0.1 || !w.fighters[0].grounded);
}

#[test]
fn falling_together_on_the_last_stock_is_not_a_loss() {
    let mut w = World::new(T2);
    for f in &mut w.fighters {
        f.stocks = 1;
        f.pos = Vec3::new(0.0, -60.0, 0.0);
    }
    run(&mut w, 2, |_| [NONE; 2]);
    assert_eq!(w.winner, None);
    assert_eq!(w.fighters.each_ref().map(|f| f.stocks), [1, 1]);
}

#[test]
fn grabs_at_the_same_time_miss() {
    let mut w = close(T2);
    let ev = run(&mut w, 30, |i| [press(if i == 0 { b::GRAB } else { 0 }); 2]);
    assert!(!ev.iter().any(|e| matches!(e, Event::Grab { .. })));
}

#[test]
fn a_shield_held_too_long_breaks_out_loud() {
    let mut w = close(T2);
    let ev = run(&mut w, 400, |_| [press(b::SHIELD), NONE]);
    assert!(ev.iter().any(|e| matches!(e, Event::ShieldBreak { who: 0 })));
}

/// Levels bring their own stages, so the rules cannot lean on the built-in one.
#[test]
fn any_sound_stage_can_be_fought_on() {
    let disc = |x, y, z, radius| Disc {
        at: Vec3::new(x, y, z),
        radius,
        ledge: x == 0.0,
    };
    let stages = [
        (5.5, vec![]),
        (8.0, vec![disc(0.0, 2.6, 0.0, 1.5)]),
        (
            16.0,
            vec![disc(6.0, 3.0, 0.0, 2.0), disc(0.0, 5.8, 0.0, 3.0), disc(-13.0, 3.4, 8.0, 1.0)],
        ),
    ];
    for (radius, platforms) in stages {
        let stage = Stage {
            radius,
            platforms,
            side: radius + 16.0,
            ..(*Arena::floating()).clone()
        };
        assert_eq!(stage.problem(), None);
        for foe in [Kind::Robot, Kind::Flyer] {
            let kinds = [Kind::Third, foe];
            let mut r = Replay::new(stage.clone().into(), kinds);
            let mut w = World::at(stage.clone().into(), kinds);
            let mut bots = [Bot::new(Level::Hard, 3), Bot::new(Level::Normal, 8)];
            let mut hits = 0;
            while w.winner.is_none() && w.time < 60 * 240 {
                let inputs = [bots[0].act(&w, 0), bots[1].act(&w, 1)];
                r.frames.push(inputs);
                w.step(inputs);
                hits += w.events.iter().filter(|e| matches!(e, Event::Hit { .. })).count();
                assert!(w.finite());
            }
            assert!(hits > 10, "only {hits} hits on {radius} against {foe:?}");
            // And the replay remembers the place.
            assert_replay(&r, &w);
        }
    }
}

/// Hanging from the near side of the main floor, having got there in some way.
fn hanging(kind: Kind, how: Action, wait: usize) -> World {
    let mut w = World::new([kind, Kind::Robot]);
    let f = &mut w.fighters[0];
    f.pos = Vec3::new(0.0, -0.6, Arena::floating().radius + 0.6);
    f.vel = Vec3::NEG_Y * 0.05;
    f.grounded = false;
    f.action = how;
    f.frame = 13;
    for _ in 0..60 {
        w.step([NONE; 2]);
        if w.fighters[0].action == Action::Ledge {
            break;
        }
    }
    assert_eq!(w.fighters[0].action, Action::Ledge, "{how:?}");
    run(&mut w, wait, |_| [NONE; 2]);
    w
}

/// Let go, jump back up, and air dodge onto the floor.
fn ledgedash(w: &mut World, jump: usize, dodge: usize) -> Vec<(Vec3, bool)> {
    (0..50)
        .map(|i| {
            let input = match i {
                0 => toward(0.0, 1.0, 0),
                _ if i == jump => toward(0.0, -1.0, b::JUMP),
                _ if i == jump + dodge => toward(0.0, -1.0, b::SHIELD | b::DOWN),
                _ if i > jump => toward(0.0, -1.0, 0),
                _ => NONE,
            };
            w.step([input, NONE]);
            (w.fighters[0].pos, w.fighters[0].grounded)
        })
        .collect()
}

#[test]
fn a_ledgedash_does_not_care_how_the_ledge_was_grabbed() {
    let rise = Action::Attack { m: Move::Rise, air: true };
    for (jump, dodge) in [(2, 6), (3, 8), (2, 10)] {
        let first = ledgedash(&mut hanging(Kind::Third, Action::Air, 20), jump, dodge);
        for how in [Action::Air, Action::Helpless, rise] {
            for wait in [9, 10, 14, 23, 60, 137] {
                let now = ledgedash(&mut hanging(Kind::Third, how, wait), jump, dodge);
                assert_eq!(now, first, "{how:?} after {wait} frames, jump {jump}, dodge {dodge}");
            }
        }
    }
}

/// Every air dodge from low enough to high enough makes it, with no holes between that only luck fills.
#[test]
fn a_ledgedash_has_a_fair_window() {
    let mut made = vec![];
    for dodge in 1..24 {
        let mut w = hanging(Kind::Third, Action::Air, 12);
        let path = ledgedash(&mut w, 2, dodge);
        if path.iter().take(2 + dodge + 6).any(|p| p.1) {
            made.push(dodge);
        }
    }
    println!("lands within six frames of an air dodge on frames {made:?}");
    assert!(made.len() >= 4, "only {made:?}");
    assert!(made.windows(2).all(|p| p[1] == p[0] + 1), "{made:?}");
}

#[test]
fn some_ledges_cannot_be_grabbed() {
    let drop = |ledge: bool, stick: f32, at: Vec3| {
        let mut s = (*Arena::floating()).clone();
        s.ledge = ledge;
        s.platforms.iter_mut().for_each(|p| p.ledge = ledge);
        let mut w = World::at(s.into(), T2);
        let f = &mut w.fighters[0];
        (f.pos, f.grounded, f.action) = (at, false, Action::Air);
        (0..40).any(|_| {
            w.step([toward(0.0, stick, 0), NONE]);
            w.fighters[0].action == Action::Ledge
        })
    };
    let radius = Arena::floating().radius;
    let floor = Vec3::new(0.0, 0.0, radius + 0.7);
    assert!(drop(true, 0.0, floor) && !drop(false, 0.0, floor));
    // A platform is only grabbed by pushing toward it.
    let p = Arena::floating().platforms[0];
    let beside = p.at + Vec3::new(0.0, -0.8, p.radius + 0.6);
    assert!(drop(true, -1.0, beside) && !drop(true, 0.0, beside) && !drop(false, -1.0, beside));
}

#[test]
fn climbing_a_platform_puts_you_on_it() {
    let mut w = World::new(T2);
    let p = Arena::floating().platforms[1];
    let f = &mut w.fighters[0];
    (f.pos, f.grounded, f.action) = (p.at + Vec3::new(0.0, -1.0, p.radius + 0.6), false, Action::Air);
    let up = (0..90).any(|_| {
        w.step([toward(0.0, -0.8, 0), NONE]);
        w.fighters[0].grounded
    });
    let f = &w.fighters[0];
    assert!(up && f.pos.y == p.at.y, "{:?} at {}", f.action, f.pos);
}

/// Feet pulled up reach the floor later, and landing never moves the feet that touch it.
#[test]
fn nobody_sinks_into_the_floor_or_jumps_on_landing() {
    for kind in [Kind::Third, Kind::Robot] {
        for m in [None, Some(b::ATTACK), Some(b::ATTACK | b::DOWN)] {
            let mut w = World::new([kind, Kind::Robot]);
            let foot = |w: &World| {
                let f = &w.fighters[0];
                f.pos.y + f.body.now.feet[0].y.min(f.body.now.feet[1].y)
            };
            let mut before = foot(&w);
            for i in 0..80 {
                let btn = if i < 2 { b::JUMP } else { m.filter(|_| i == 12).unwrap_or(0) };
                let was = w.fighters[0].grounded;
                w.step([press(btn), NONE]);
                let now = foot(&w);
                if !was && w.fighters[0].grounded {
                    assert!(now - before < 0.12, "{kind:?} {m:?}: feet went from {before} to {now}");
                }
                before = now;
            }
            assert!(w.fighters[0].grounded);
        }
    }
}

/// How someone caught in a move of many hits holds the stick.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Escape {
    Still,
    /// Away all the time.
    Hold,
    /// Away again and again from long before, as fast as a thumb goes.
    Mash,
    /// Two pushes, but only well after each hit has landed.
    Late,
    /// Two pushes as each hit after the first lands.
    Read,
}

/// Catch someone with the first hit of `m`, and count how many of its hits land.
fn caught(by: Kind, m: Move, height: f32, how: Escape, side: Vec2) -> usize {
    let mut w = level(open([by, Kind::Third]));
    w.fighters[0].pos = Vec3::new(0.0, 3.0, 0.0);
    w.fighters[1].pos = Vec3::new(0.45, 3.0 + height, 0.0);
    for f in &mut w.fighters {
        f.grounded = false;
        f.vel = Vec3::ZERO;
    }
    w.fighters[0].facing = Vec2::X;
    // Someone who mashes was already at it.
    for i in 0..if how == Escape::Mash { 32 } else { 0 } {
        w.step([NONE, Input::new(if i % 4 < 2 { side } else { Vec2::ZERO }, Vec2::ZERO, 0)]);
    }
    w.fighters[0].pos = Vec3::new(0.0, 3.0, 0.0);
    w.fighters[0].vel = Vec3::ZERO;
    w.fighters[0].grounded = false;
    w.fighters[0].facing = Vec2::X;
    w.fighters[1].grounded = false;
    w.fighters[0].action = Action::Attack { m, air: true };
    w.fighters[0].frame = 0;
    let (mut hits, mut since) = (0, 99);
    for i in 0..90usize {
        let go = match how {
            Escape::Still => false,
            Escape::Hold => true,
            Escape::Mash => i % 4 < 2,
            Escape::Late => hits > 0 && (matches!(since, 7..=8) || since >= 10),
            // Just before the hit, let go, and once more during the freeze.
            Escape::Read => {
                let f = &w.fighters[0];
                let next = move_data(by, m).unwrap().hits.iter().map(|h| h.frames.0).find(|n| *n > f.frame);
                hits > 0 && (next.is_some_and(|n| n - f.frame <= 2 && f.hitlag == 0) || f.hitlag > 0 && since >= 2)
            }
        };
        let stick = if go { side } else { Vec2::ZERO };
        if hits == 0 {
            // Stays where it catches him.
            w.fighters[1].pos = Vec3::new(0.45, 3.0 + height, 0.0);
            w.fighters[1].vel = Vec3::ZERO;
        }
        w.step([NONE, Input::new(stick, Vec2::ZERO, 0)]);
        since += 1;
        if hit(&w.events, 1) {
            hits += 1;
            since = 0;
        }
        if !matches!(w.fighters[0].action, Action::Attack { .. }) {
            break;
        }
    }
    hits
}

#[test]
fn a_move_of_many_hits_is_only_escaped_by_reading_it() {
    for (by, m, height, side) in [
        (Kind::Third, Move::SkySpin, 0.0, Vec2::X),
        (Kind::Third, Move::Rise, 0.0, Vec2::X),
        (Kind::Flyer, Move::Uair, 1.0, Vec2::Y),
    ] {
        let all = move_data(by, m).unwrap().hits.len();
        for how in [Escape::Still, Escape::Hold, Escape::Mash, Escape::Late, Escape::Read] {
            println!(
                "{m:?} {how:?}: {:?} of {all}",
                [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].map(|s| caught(by, m, height, how, s))
            );
        }
        for how in [Escape::Still, Escape::Hold, Escape::Mash, Escape::Late] {
            assert_eq!(caught(by, m, height, how, side), all, "{m:?} {how:?}");
        }
        assert!(caught(by, m, height, Escape::Read, side) < all, "{m:?} cannot be escaped");
    }
}

/// How far a hit moves its victim before the launch, with this stick on each frame of the freeze.
fn nudge(stick: impl Fn(u16) -> Vec2) -> f32 {
    let mut w = level(close(T2));
    for f in &mut w.fighters {
        f.pos = Vec3::new(-f.pos.z, 0.0, 0.0);
        f.prev = f.pos;
    }
    let smash = Input::new(Vec2::ZERO, Vec2::X, 0);
    let (mut at, mut last) = (None, 0.0);
    for i in 0..60 {
        let f = &w.fighters[1];
        let s = if at.is_some() { stick(f.hitlag) } else { Vec2::ZERO };
        let before = f.pos;
        w.step([if i == 0 { smash } else { NONE }, Input::new(s, Vec2::ZERO, 0)]);
        if at.is_none() && hit(&w.events, 1) {
            at = Some(before);
        }
        if let Some(from) = at {
            last = (w.fighters[1].pos - from).x;
            if w.fighters[1].hitlag == 0 {
                break;
            }
        }
    }
    last.abs() / dreamland_fight::fighter::PUSH
}

#[test]
fn two_pushes_count_and_holding_adds_half_of_one() {
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.04, "{a} is not {b}");
    // Pushed at the start and let go: one push.
    near(nudge(|left| if left > 8 { Vec2::X } else { Vec2::ZERO }), 1.0);
    // Held to the end: one, and half of one.
    near(nudge(|_| Vec2::X), 1.5);
    // Three pushes: two count. Holding still adds its half on top.
    let three = |hold: bool| {
        move |left: u16| {
            if !left.is_multiple_of(3) && left > 2 || hold && left <= 2 {
                Vec2::X
            } else {
                Vec2::ZERO
            }
        }
    };
    near(nudge(three(false)), 2.0);
    near(nudge(three(true)), 2.5);
}

#[test]
fn someone_reeling_can_be_grabbed_but_not_twice_in_a_row() {
    let mut w = close(T2);
    w.fighters[1].hurt(3.0, 72.0, 60.0, 0.0, Vec2::ZERO);
    let ev = run(&mut w, 14, |i| [press(if i == 0 { b::GRAB } else { 0 }), NONE]);
    assert!(ev.iter().any(|e| matches!(e, Event::Grab { by: 0, .. })), "caught out of hitstun");
    // Thrown down, and grabbed at again at once.
    let ev = run(&mut w, 60, |i| {
        [
            press(if i < 6 {
                0
            } else if i == 8 {
                b::DOWN
            } else if i.is_multiple_of(2) {
                b::GRAB
            } else {
                0
            }),
            NONE,
        ]
    });
    assert!(hit(&ev, 1));
    assert!(!ev.iter().any(|e| matches!(e, Event::Grab { .. })), "no chain grabs");
}

#[test]
fn the_same_move_over_and_over_gets_weaker() {
    let mut f = Fighter::new(Kind::Third, Vec3::ZERO, Vec2::X);
    let id = Move::UpTilt.id();
    assert_eq!(f.freshness(id), 1.0);
    let mut last = 1.0;
    for _ in 0..9 {
        f.wear(id);
        assert!(f.freshness(id) < last);
        last = f.freshness(id);
    }
    assert!(last > 0.5);
    for _ in 0..9 {
        f.wear(Move::Nair.id());
    }
    assert_eq!(f.freshness(id), 1.0);
}

#[test]
fn three_punches_in_a_row_are_a_string() {
    for foe in [Kind::Third, Kind::Robot] {
        for percent in [0.0, 60.0] {
            let mut w = close([Kind::Third, foe]);
            w.fighters[1].percent = percent;
            let ev = run(&mut w, 60, |i| [press(if i % 6 < 3 { b::ATTACK } else { 0 }), NONE]);
            let best = ev.iter().map(|e| if let Event::Hit { strung, .. } = e { *strung } else { 0 }).max();
            assert!(best >= Some(3), "{foe:?} at {percent}: {best:?}");
        }
    }
}

/// Whether some jump and some wait after it lands `c` out of a down throw before the victim can act.
fn down_throw_into(foe: Kind, percent: f32, c: Vec2, buttons: u8) -> bool {
    let mut w = close([Kind::Third, foe]);
    w.fighters[1].percent = percent;
    w.fighters[1].grounded = true;
    w.fighters[1].pos = Vec3::new(0.0, 0.0, -0.4);
    w.fighters[1].action = Action::Held;
    w.fighters[0].action = Action::Throwing { t: data::Throw::Down };
    run(&mut w, data::Throw::Down.total() as usize + 6, |_| [NONE; 2]);
    [0, 2, 12].iter().any(|jump| {
        (0..30).any(|wait| {
            let mut w = w.clone();
            for i in 0..wait + 14 {
                let to = w.fighters[1].pos - w.fighters[0].pos;
                let stick = Vec2::new(to.x, to.z).clamp_length_max(1.0);
                let jump = if i < *jump { b::JUMP } else { 0 };
                let go = i == wait;
                w.step([
                    Input::new(
                        if go { Vec2::ZERO } else { stick },
                        if go { c } else { Vec2::ZERO },
                        jump | if go { buttons } else { 0 },
                    ),
                    NONE,
                ]);
                if w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, strung: 2.., .. })) {
                    return true;
                }
            }
            false
        })
    })
}

#[test]
fn a_down_throw_leads_on() {
    for foe in [Kind::Third, Kind::Robot] {
        for percent in [0.0, 30.0, 60.0, 90.0] {
            let all = [("neutral air", Vec2::ZERO, b::ATTACK), ("up air", Vec2::Y, 0)];
            assert!(
                all.iter().any(|(_, c, k)| down_throw_into(foe, percent, *c, *k)),
                "{foe:?} at {percent}"
            );
        }
    }
}

/// Whenever a fast fall is asked for, in a short jump or a full one, it ends on the floor.
#[test]
fn a_fast_fall_never_misses_the_stage() {
    for kind in [Kind::Third, Kind::Robot] {
        for up in [1, 6] {
            for when in 0..50 {
                for tap in [1, 2, 40] {
                    let mut w = World::new([kind, Kind::Robot]);
                    w.fighters[0].pos = Vec3::new(0.0, 0.0, 1.0);
                    run(&mut w, 90, |i| {
                        let mut buttons = if i < up { b::JUMP } else { 0 };
                        if i >= when && i < when + tap || tap == 2 && i >= when && i % 2 == 0 {
                            buttons |= b::DOWN;
                        }
                        [press(buttons), NONE]
                    });
                    let f = &w.fighters[0];
                    assert!(
                        f.grounded && f.pos.x.hypot(f.pos.z) < 2.0,
                        "{kind:?} {up} {when} {tap}: {:?} {}",
                        f.action,
                        f.pos
                    );
                }
            }
        }
    }
}

/// Both in the air next to each other, and a grab.
fn air_grab(foe: Kind, percent: f32, then: Input) -> (World, Vec<Event>) {
    let mut w = close([Kind::Third, foe]);
    for f in &mut w.fighters {
        f.pos.y = 2.0;
        f.pos.z *= 0.6;
        f.prev = f.pos;
        f.grounded = false;
        f.set(Action::Air);
    }
    w.fighters[1].percent = percent;
    let ev = run(&mut w, 26, |i| {
        [
            if i < 2 {
                press(b::GRAB)
            } else if i > 14 {
                then
            } else {
                NONE
            },
            NONE,
        ]
    });
    (w, ev)
}

#[test]
fn a_grab_in_the_air_throws_any_way() {
    let mut mine = NONE;
    let launch = |ev: &[Event]| {
        ev.iter()
            .find_map(|e| if let Event::Hit { away, .. } = e { Some(*away) } else { None })
    };
    let go = |x: f32, z: f32| Input::new(Vec2::new(x, z), Vec2::ZERO, 0);
    let mut all = vec![(press(b::DOWN), Vec3::NEG_Y), (press(b::JUMP), Vec3::Y)];
    for (x, z) in [(0.0, 1.0), (0.0, -1.0)] {
        all.push((go(x, z), Vec3::new(x, 0.8, z)));
    }
    for (input, way) in all {
        let (mut w, mut ev) = air_grab(Kind::Third, 40.0, input);
        assert!(ev.iter().any(|e| matches!(e, Event::Grab { by: 0, .. })));
        ev.extend(run(&mut w, 20, |_| [NONE; 2]));
        let to = launch(&ev).expect("thrown");
        assert!(to.dot(way.normalize()) > 0.95, "{way}: {to}");
        mine = input;
    }
    // Somebody standing is out of its reach.
    let mut w = close([Kind::Third, Kind::Robot]);
    w.fighters[0].grounded = false;
    w.fighters[0].pos.y = 0.6;
    w.fighters[0].set(Action::Air);
    let ev = run(&mut w, 30, |i| [if i < 2 { press(b::GRAB) } else { mine }, NONE]);
    assert!(!ev.iter().any(|e| matches!(e, Event::Grab { .. })));
}

/// Thrown onto the floor you lie there, or land on your feet if you were ready for it. Either way
/// the thrower is there in time.
#[test]
fn a_throw_down_from_the_air_is_a_tech_chase() {
    for foe in Kind::ALL {
        for percent in [0.0, 60.0, 150.0] {
            for tech in [false, true] {
                let (mut w, _) = air_grab(foe, percent, press(b::DOWN));
                let mut floor = 0;
                let mut ready = 0;
                for i in 0..70 {
                    let [a, o] = &w.fighters;
                    if floor == 0 && matches!(o.action, Action::Down | Action::Tech { .. }) {
                        assert_eq!(matches!(o.action, Action::Tech { .. }), tech, "{foe:?} {percent}");
                        floor = i;
                    }
                    if floor > 0 && ready == 0 && a.grounded && a.action == Action::Idle {
                        ready = i;
                    }
                    let shield = if tech && !w.fighters[1].grounded && i % 30 == 4 {
                        b::SHIELD
                    } else {
                        0
                    };
                    w.step([press(b::DOWN), press(shield)]);
                }
                assert!(
                    floor > 0 && ready > 0 && ready < floor + 26,
                    "{foe:?} {percent} {tech}: {floor} {ready}"
                );
            }
        }
    }
}

/// Whatever happens, nobody leaves the line they fight on, and it stays where it is.
#[test]
fn a_fight_is_flat() {
    for (seed, kinds) in [[Kind::Third, Kind::Robot], [Kind::Flyer, Kind::Ball], [Kind::Third; 2]]
        .into_iter()
        .enumerate()
    {
        let mut w = World::new(kinds);
        let line = w.line;
        let mut bots = [1, 2].map(|k| Bot::new(Level::Hard, seed as u32 * 7 + k));
        for t in 0..3600 {
            let mut i = [0, 1].map(|k| bots[k].act(&w, k));
            // And somebody who pushes the stick every which way.
            let way = Vec2::from_angle(t as f32 * 0.37);
            i[0].stick = Input::new(i[0].stick() + way * 0.4, Vec2::ZERO, 0).stick;
            w.step(i);
            assert_eq!(w.line, line);
            for f in &w.fighters {
                assert!(flat(f.pos).perp_dot(line).abs() < 1e-3, "{t}: {:?} at {}", f.action, f.pos);
            }
        }
    }
}

/// The stick by itself picks what goes up and down: a flick is a smash, less is a tilt.
#[test]
fn up_and_down_are_up_and_down() {
    let up = w_up(World::new([Kind::Third; 2]).line);
    let first = |push: &dyn Fn(usize) -> Input| {
        let mut w = close([Kind::Third; 2]);
        for i in 0..14 {
            w.step([push(i), NONE]);
            if let Action::Attack { m, .. } = w.fighters[0].action {
                return Some(m);
            }
        }
        None
    };
    let at = |y: f32, buttons: u8| toward(up.x * y, up.y * y, buttons);
    let held = |y: f32| first(&|i| at(y, if i == 10 { b::ATTACK } else { 0 }));
    let flick = |y: f32| first(&|i| if i < 2 { NONE } else { at(y, b::ATTACK) });
    assert_eq!([flick(1.0), flick(-1.0)], [Some(Move::UpSmash), Some(Move::DownSmash)]);
    assert_eq!([held(1.0), held(-1.0)], [Some(Move::UpTilt), Some(Move::DownTilt)]);
    for (y, m) in [(1.0, Move::UpTilt), (-1.0, Move::DownTilt)] {
        assert_eq!(first(&|_| at(y, b::ATTACK | b::TILT)), Some(m));
    }
    assert_eq!(first(&|i| at(1.0, if i == 5 { b::SPECIAL } else { 0 })), Some(Move::Rise));
    // Down crouches, and up does nothing by itself.
    let mut w = close([Kind::Third; 2]);
    run(&mut w, 8, |_| [at(-1.0, 0), at(1.0, 0)]);
    assert_eq!([w.fighters[0].action, w.fighters[1].action], [Action::Crouch, Action::Idle]);
}

#[test]
fn only_a_recent_flick_smashes() {
    use Move::*;
    let line = open(T2).line;
    let up = w_up(line);
    for (axis, window, smash, tilt) in [
        (line, 6, ForwardSmash, ForwardTilt),
        (-line, 6, ForwardSmash, ForwardTilt),
        (up, 4, UpSmash, UpTilt),
        (-up, 4, DownSmash, DownTilt),
    ] {
        let mut w = open(T2);
        w.step([Input::new(axis * 0.5, Vec2::ZERO, b::ATTACK), NONE]);
        assert_eq!(w.fighters[0].action, Action::Attack { m: tilt, air: false });
        let mut w = open(T2);
        run(&mut w, window, |_| [Input::new(axis * 0.5, Vec2::ZERO, 0), NONE]);
        w.step([Input::new(axis, Vec2::ZERO, b::ATTACK), NONE]);
        assert_eq!(
            w.fighters[0].action,
            Action::Attack { m: tilt, air: false },
            "already leaning {axis}"
        );
        for delay in [0, window - 1, window, 15] {
            let mut w = open(T2);
            run(&mut w, delay, |_| [Input::new(axis, Vec2::ZERO, 0), NONE]);
            w.step([Input::new(axis, Vec2::ZERO, b::ATTACK), NONE]);
            let m = if delay > 0 && smash == ForwardSmash {
                DashAttack
            } else if delay < window {
                smash
            } else {
                tilt
            };
            assert_eq!(w.fighters[0].action, Action::Attack { m, air: false }, "{axis} + {delay}");
        }
    }
}

#[test]
fn attacking_forward_out_of_a_dash_or_run_lunges_unless_a_tilt_or_c_stick_attack_was_requested() {
    for delay in [1, 6, 10, 15] {
        for (buttons, c, want) in [
            (b::ATTACK, Vec2::ZERO, Move::DashAttack),
            (b::ATTACK | b::TILT, Vec2::ZERO, Move::ForwardTilt),
            (0, Vec2::X, Move::ForwardSmash),
        ] {
            let mut w = open(T2);
            let go = Input::new(w.line, Vec2::ZERO, 0);
            run(&mut w, delay, |_| [go, NONE]);
            w.step([Input::new(w.line, c, buttons), NONE]);
            assert_eq!(w.fighters[0].action, Action::Attack { m: want, air: false }, "delay {delay}");
        }
    }
}

#[test]
fn a_neutral_attack_early_in_the_dash_lunges_and_a_late_one_waits_to_jab() {
    for delay in [1, 6, 7, 10, 11, 15] {
        let mut w = open(T2);
        let go = Input::new(w.line, Vec2::ZERO, 0);
        run(&mut w, delay, |i| [if i == 0 || delay == 15 { go } else { NONE }, NONE]);
        w.step([press(b::ATTACK), NONE]);
        let m = if delay <= 6 { Move::DashAttack } else { Move::Jab1 };
        if (7..11).contains(&delay) {
            for _ in delay..11 {
                assert_eq!(w.fighters[0].action, Action::Dash);
                w.step([go, NONE]);
            }
        }
        assert_eq!(w.fighters[0].action, Action::Attack { m, air: false }, "delay {delay}");
    }
}

#[test]
fn nine_recovery_frames_remember_the_move_and_aim_but_ten_forget_it() {
    use Move::*;
    let left = -open(T2).line;
    for (press, m) in [
        (Input::new(left, Vec2::ZERO, b::ATTACK), ForwardSmash),
        (Input::new(left, Vec2::ZERO, b::ATTACK | b::TILT), ForwardTilt),
        (Input::new(left, Vec2::ZERO, b::SPECIAL), Rush),
        (Input::new(Vec2::ZERO, Vec2::NEG_X, b::TILT), ForwardTilt),
        (Input::new(Vec2::ZERO, Vec2::NEG_X, 0), ForwardSmash),
    ] {
        for lag in [10, 11] {
            let mut w = open(T2);
            w.fighters[0].set(Action::Land { lag });
            w.step([press, NONE]);
            for _ in 1..lag {
                w.step([Input::new(-left, Vec2::ZERO, 0), NONE]);
            }
            let f = &w.fighters[0];
            if lag == 10 {
                assert_eq!(f.action, Action::Attack { m, air: false });
                assert!(f.facing.dot(left) > 0.99);
            } else {
                assert_eq!(f.action, Action::Idle);
            }
        }
    }
}

#[test]
fn a_frozen_press_waits_out_the_hit_and_only_the_last_attack_comes_out_once() {
    let mut w = open(T2);
    let f = &mut w.fighters[0];
    f.set(Action::Land { lag: 4 });
    f.hitlag = 18;
    w.step([press(b::SPECIAL), NONE]);
    let held = Input::new(Vec2::ZERO, Vec2::Y, b::TILT);
    let events = run(&mut w, 70, |_| [held, NONE]);
    let swings: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Fighter {
                who: 0,
                cue: Cue::Swing(m),
            } => Some(*m),
            _ => None,
        })
        .collect();
    assert_eq!(swings, [Move::UpTilt]);
}

#[test]
fn c_stick_mode_changes_ground_moves_not_aerials() {
    use Move::*;
    for (c, smash, tilt, aerial) in [
        (Vec2::X, ForwardSmash, ForwardTilt, Fair),
        (Vec2::NEG_X, ForwardSmash, ForwardTilt, Bair),
        (Vec2::Y, UpSmash, UpTilt, Uair),
        (Vec2::NEG_Y, DownSmash, DownTilt, Dair),
    ] {
        for (buttons, ground) in [(0, smash), (b::TILT, tilt)] {
            for air in [false, true] {
                let mut w = open(T2);
                if air {
                    let f = &mut w.fighters[0];
                    f.pos.y = 3.0;
                    f.grounded = false;
                    f.set(Action::Air);
                }
                w.step([Input::new(Vec2::ZERO, c, buttons), NONE]);
                let m = if air { aerial } else { ground };
                assert_eq!(w.fighters[0].action, Action::Attack { m, air });
            }
        }
    }
}

/// A gentle push only turns him, and all the way is a dash at once.
#[test]
fn a_light_push_walks_and_a_hard_one_dashes() {
    for kind in Kind::ALL.into_iter().filter(|k| *k != Kind::Flyer) {
        let mut w = World::new([kind, Kind::Third]);
        let (line, from) = (w.line, w.fighters[0].pos);
        // Round first, at once, and then off, slower than any dash.
        w.step([toward(line.x * -0.5, line.y * -0.5, 0), NONE]);
        assert_eq!((w.fighters[0].action, w.fighters[0].facing), (Action::Walk, -line));
        run(&mut w, 40, |_| [toward(line.x * -0.5, line.y * -0.5, 0), NONE]);
        let f = &w.fighters[0];
        let went = flat(f.pos - from).dot(-line);
        assert!(f.action == Action::Walk && (0.4..2.0).contains(&went), "{kind:?}: {went} m");
        assert!(flat(f.vel).length() < f.stats().dash * 0.6);
        // Everything can come out of it, and it stops where it is let go.
        let mut hit = w.clone();
        hit.step([toward(line.x * -0.5, line.y * -0.5, b::ATTACK), NONE]);
        assert!(
            matches!(hit.fighters[0].action, Action::Attack { m: Move::ForwardTilt, .. }),
            "{kind:?}"
        );
        let mut stop = w.clone();
        let at = stop.fighters[0].pos;
        run(&mut stop, 20, |_| [NONE; 2]);
        assert!(stop.fighters[0].action == Action::Idle && flat(stop.fighters[0].pos - at).length() < 0.25);
        w.step([toward(line.x, line.y, 0), NONE]);
        assert_eq!(w.fighters[0].action, Action::Dash);
    }
}

/// From standing he picks up speed and leans into it, and nothing jumps on the way into the run.
#[test]
fn a_dash_starts_evenly() {
    for kind in jumpers() {
        let mut w = World::at(Arena::ring(30.0), [kind, Kind::Third]);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, -25.0);
        let line = w.line;
        let (mut speeds, mut hips) = (vec![0.0], vec![]);
        for _ in 0..30 {
            w.step([toward(line.x, line.y, 0), NONE]);
            let f = &w.fighters[0];
            speeds.push(flat(f.pos - f.prev).length());
            hips.push((f.body.now.hips - f.body.last.hips).length());
        }
        let top = w.fighters[0].stats().dash;
        assert!(
            speeds.windows(2).all(|p| p[1] >= p[0] - 1e-5 && p[1] - p[0] < 0.35 * top),
            "{kind:?}: {speeds:?}"
        );
        assert!(speeds[3] < 0.95 * top && speeds[4] > 0.99 * top, "{kind:?}: {speeds:?}");
        if kind == Kind::Third {
            assert!(hips.iter().all(|h| *h < 0.06), "{hips:?}");
        }
    }
}

/// A tap carries him a step, not across the stage.
#[test]
fn a_dash_is_short() {
    for kind in Kind::ALL.into_iter().filter(|k| *k != Kind::Flyer) {
        let mut w = World::new([kind, Kind::Third]);
        let (line, from) = (w.line, w.fighters[0].pos);
        run(&mut w, 40, |i| [if i < 3 { toward(line.x, line.y, 0) } else { NONE }, NONE]);
        let went = flat(w.fighters[0].pos - from).length();
        assert!((0.6..1.9).contains(&went), "{kind:?}: {went} m");
    }
}

/// How far each leg of a dash dance goes, turning the stick every so many frames.
fn legs(every: usize) -> Vec<f32> {
    let mut w = World::at(Arena::ring(30.0), T2);
    w.fighters[1].pos = Vec3::new(0.0, 0.0, -25.0);
    w.fighters[0].pos = Vec3::ZERO;
    let line = w.line;
    let (mut x, mut way, mut turns) = (0.0f32, 0.0f32, vec![]);
    for i in 0..120 {
        w.step([
            toward(
                line.x * if (i / every).is_multiple_of(2) { 1.0 } else { -1.0 },
                line.y * if (i / every).is_multiple_of(2) { 1.0 } else { -1.0 },
                0,
            ),
            NONE,
        ]);
        let now = flat(w.fighters[0].pos).dot(line);
        if (now - x) * way < 0.0 {
            turns.push(x);
        }
        (way, x) = ((now - x), now);
    }
    turns.windows(2).map(|p| (p[1] - p[0]).abs()).collect()
}

/// However fast the stick goes to and fro, no leg is a stutter, and the longest is not far.
#[test]
fn a_dash_dance_has_a_good_size() {
    for every in 2..=11 {
        let l = legs(every);
        println!("{every}: {l:.2?}");
        assert!(l.len() >= 6, "{every}: {l:?}");
        assert!(l.iter().all(|x| (0.9..2.0).contains(x)), "{every}: {l:?}");
    }
    let (short, long) = (legs(3)[2], legs(11)[2]);
    assert!(long > short * 1.3, "{short} {long}");
}

#[test]
fn dash_charge_counts_only_timed_reversals() {
    let right = toward(1.0, 0.0, 0);
    let left = toward(-1.0, 0.0, 0);
    for (ticks, gain) in [(6, 0.0), (7, 1.0), (11, 1.0), (12, 0.0)] {
        let mut w = level(World::new(T2));
        w.fighters[0].energy = 30.0;
        for _ in 0..ticks {
            w.step([right, NONE]);
        }
        assert_eq!(w.fighters[0].energy, 30.0);
        for _ in 0..12 {
            w.step([left, NONE]);
            assert_eq!(w.fighters[0].energy, 30.0 + gain, "turned after {ticks} ticks");
        }
    }

    let mut w = level(World::new(T2));
    w.fighters[0].energy = 30.0;
    for i in 0..35 {
        w.step([if i % 2 == 0 { right } else { left }, NONE]);
        assert_eq!(w.fighters[0].energy, 30.0);
    }
}

#[test]
fn dash_charge_stops_at_starting_energy_without_draining_more() {
    for (kind, start, end) in [
        (Kind::Third, 30.0, 33.0),
        (Kind::Ball, START_ENERGY - 1.5, START_ENERGY),
        (Kind::Third, 99.0, 99.0),
        (Kind::Robot, 30.0, 30.0),
        (Kind::Flyer, 30.0, 30.0),
    ] {
        let mut w = level(World::new([kind, Kind::Robot]));
        w.fighters[0].energy = start;
        for way in [1.0, -1.0, 1.0, -1.0] {
            for _ in 0..9 {
                w.step([toward(way, 0.0, 0), NONE]);
            }
        }
        assert_eq!(w.fighters[0].energy, end, "{kind:?} at {start}");
    }
}

/// Whatever he is doing and however it is broken off, he faces one way or the other, never the viewer.
#[test]
fn everyone_always_faces_along_the_line() {
    use dreamland_fight::bot::{Bot, Level, Policy};
    for (seed, kinds) in [[Kind::Third, Kind::Robot], [Kind::Flyer, Kind::Third], [Kind::Ball, Kind::Third]]
        .into_iter()
        .enumerate()
    {
        let mut w = World::new(kinds);
        let mut bots = [Bot::new(Level::Hard, seed as u32), Bot::new(Level::Hard, seed as u32 + 9)];
        for _ in 0..3600 {
            let input = std::array::from_fn(|i| bots[i].act(&w, i));
            w.step(input);
            for f in &w.fighters {
                assert!(f.facing.dot(w.line).abs() > 0.9999, "{:?} {:?} {}", f.kind, f.action, f.facing);
            }
        }
    }
}

fn w_up(line: Vec2) -> Vec2 {
    dreamland_fight::world::up(line)
}

#[test]
fn left_stays_left_when_they_pass_each_other() {
    let mut w = close([Kind::Third, Kind::Robot]);
    let line = w.line;
    let x = |w: &World| flat(w.fighters[1].pos - w.fighters[0].pos).dot(w.line);
    let before = x(&w);
    // Over them and down on the other side, holding the same way all along.
    run(&mut w, 60, |i| {
        [toward(line.x, line.y, if i < 12 { 4 } else { 0 }), Input::default()]
    });
    assert!(before > 0.0 && x(&w) < 0.0, "{before} {}", x(&w));
    assert!(w.line.dot(line) > 0.98, "{}", w.line);
}

/// Walking into a fight from anywhere: across from each other, on the line, and seen from the nearer side.
#[test]
fn a_fight_begins_where_you_walked_in() {
    for i in 0..12 {
        let way = Vec2::from_angle(i as f32 * 0.55);
        for look in [Vec2::NEG_Y, Vec2::X, -way] {
            let mut w = World::at(Arena::ring(6.0), [Kind::Third, Kind::Robot]);
            w.meet(way * 5.9, look);
            let [a, c] = &w.fighters;
            let d = flat(c.pos - a.pos).normalize();
            assert!(d.dot(a.facing) > 0.99 && d.dot(c.facing) < -0.99);
            assert!(d.perp_dot(w.line).abs() < 0.01);
            assert!(dreamland_fight::world::up(w.line).dot(look) > -0.01);
            assert!(flat(a.pos).length() < 6.0);
        }
    }
}

/// Left is left and right is right with the right stick, whichever way the fighter looks and whoever it is.
#[test]
fn a_smash_goes_to_the_side_that_is_pressed() {
    for (who, looks, side, foe) in (0..16).map(|n: usize| (n & 1, n & 2 > 0, n & 4 > 0, n & 8 > 0)) {
        let sign = |right: bool| if right { 1.0 } else { -1.0 };
        for air in [false, true] {
            let mut w = close([Kind::Third; 2]);
            let line = w.line;
            // Out of reach, so that nobody gets in the way, and on either side.
            let at = |k: f32, y: f32| Vec3::new(line.x * k, y, line.y * k);
            let here = if foe { 1.0 } else { -1.0 } * if who == 0 { -1.5 } else { 1.5 };
            let y = if air { 1.6 } else { 0.0 };
            for (i, k) in [(who, here), (1 - who, -here)] {
                let f = &mut w.fighters[i];
                f.pos = at(k, if i == who { y } else { 0.0 });
                f.prev = f.pos;
            }
            let f = &mut w.fighters[who];
            f.facing = line * sign(looks);
            if air {
                (f.grounded, f.action) = (false, Action::Air);
            }
            let push = Input::new(Vec2::ZERO, Vec2::X * sign(side), 0);
            w.step([0, 1].map(|i| if i == who { push } else { NONE }));
            let f = &w.fighters[who];
            let Action::Attack { m, .. } = f.action else {
                panic!("{:?}", f.action)
            };
            let hits = if m == Move::Bair { -f.facing } else { f.facing };
            let want = match air {
                false => Move::ForwardSmash,
                true if looks == side => Move::Fair,
                true => Move::Bair,
            };
            assert_eq!(m, want);
            assert!(hits.dot(line) * sign(side) > 0.9, "{who} {looks} {side} {foe} {air}: {hits}");
        }
    }
}

fn ball_at(gap: f32) -> World {
    let mut w = level(World::new([Kind::Ball, Kind::Third]));
    w.fighters[0].pos = Vec3::new(-gap / 2.0, 0.0, 0.0);
    w.fighters[1].pos = Vec3::new(gap / 2.0, 0.0, 0.0);
    // Everybody settled, facing each other.
    run(&mut w, 30, |_| [NONE; 2]);
    w.fighters.iter_mut().for_each(|f| f.energy = 60.0);
    w
}

/// What the first one does with the wormhole held, and the other with `foe`: the last world, and whether it swallowed.
fn sucked(gap: f32, frames: usize, foe: Input, stick: Vec2) -> (World, bool) {
    let mut w = ball_at(gap);
    let mut gone = false;
    for _ in 0..frames {
        let way = if gone { stick } else { Vec2::ZERO };
        w.step([Input::new(way, Vec2::ZERO, if gone { 0 } else { b::SPECIAL }), foe]);
        gone |= matches!(w.fighters[0].action, Action::Throwing { .. });
    }
    (w, gone)
}

#[test]
fn the_wormhole_draws_them_in() {
    // Whoever stands there goes in, behind a shield too. Whoever runs gets away, and too far off nothing happens.
    assert!(sucked(2.6, 90, NONE, Vec2::ZERO).1);
    assert!(sucked(1.8, 90, press(b::SHIELD), Vec2::ZERO).1);
    let (w, gone) = sucked(2.8, 60, toward(1.0, 0.0, 0), Vec2::ZERO);
    assert!(!gone && w.fighters[1].pos.x > 3.0, "{gone} {}", w.fighters[1].pos);
    let (w, gone) = sucked(7.0, 90, NONE, Vec2::ZERO);
    assert!(!gone && (w.fighters[1].pos.x - 3.5).abs() < 0.05);
    // It takes energy, and never all of it.
    assert!((1.0..60.0).contains(&w.fighters[0].energy));
}

#[test]
fn the_wormhole_lets_them_out_where_the_stick_says() {
    for (stick, x, y) in [(Vec2::ZERO, 1.0, 0.0), (Vec2::NEG_X, -1.0, 0.0), (Vec2::Y, 0.0, 1.0)] {
        let mut w = ball_at(2.0);
        let (mut from, mut hurt) = (None, false);
        for _ in 0..110 {
            let inside = matches!(w.fighters[0].action, Action::Throwing { .. });
            let up = Input::new(
                if inside { stick } else { Vec2::ZERO },
                Vec2::ZERO,
                if inside { 0 } else { b::SPECIAL },
            );
            // Up is up in the picture, whichever way that lies on the ground.
            let up = if inside && y > 0.0 {
                Input::new(Vec2::ZERO, Vec2::Y, 0)
            } else {
                up
            };
            w.step([up, NONE]);
            let (f, o) = (&w.fighters[0], &w.fighters[1]);
            if inside && f.frame == 10 {
                assert_eq!(o.there.1, 0.0, "still to be seen");
            }
            if hit(&w.events, 1) {
                from = Some(o.pos - f.pos);
                hurt = o.percent > 0.0 && o.there.1 == 1.0;
                break;
            }
        }
        let from = from.expect("never let go");
        assert!(hurt);
        assert!(
            if x == 0.0 {
                from.y > 1.2 && from.x.abs() < 0.3
            } else {
                from.x * x > 0.9
            },
            "{stick} {from}"
        );
    }
}

#[test]
fn two_wormholes_swallow_nobody() {
    let mut w = level(World::new([Kind::Ball; 2]));
    for (f, x) in w.fighters.iter_mut().zip([-1.4, 1.4]) {
        f.pos = Vec3::new(x, 0.0, 0.0);
    }
    run(&mut w, 30, |_| [NONE; 2]);
    for _ in 0..100 {
        w.step([press(b::SPECIAL); 2]);
        assert!(
            w.fighters
                .iter()
                .all(|f| !matches!(f.action, Action::Throwing { .. } | Action::Held))
        );
    }
}

#[test]
fn the_round_one_jumps_five_times_in_the_air() {
    let jumps = |energy: f32| {
        let mut w = ball_at(6.0);
        (w.fighters[0].pos.y, w.fighters[0].grounded, w.fighters[0].action) = (3.0, false, Action::Air);
        w.fighters[0].energy = energy;
        let (mut n, mut spent) = (0, vec![]);
        for i in 0..160 {
            if energy < 10.0 {
                w.fighters[0].energy = energy; // it comes back by itself
            }
            if w.fighters[0].grounded {
                break;
            }
            let before = w.fighters[0].energy;
            w.step([press(if i % 16 == 0 { b::JUMP } else { 0 }), NONE]);
            if w.events.contains(&Event::Fighter { who: 0, cue: Cue::AirJump }) {
                n += 1;
                spent.push(before - w.fighters[0].energy > 1.0);
            }
        }
        (n, spent)
    };
    // The last three take a little, and without it there are only two. None of them ever blacks it out.
    assert_eq!(jumps(60.0), (5, vec![false, false, true, true, true]));
    assert_eq!(jumps(4.0).0, 2);
}

#[test]
fn the_round_one_comes_down_with_a_wave() {
    let mut w = ball_at(4.0);
    let (mut top, mut wave, mut struck) = (0.0f32, false, false);
    for i in 0..110 {
        w.step([press(if i < 2 { b::JUMP | b::SPECIAL } else { 0 }), NONE]);
        top = top.max(w.fighters[0].pos.y);
        wave |= w.bolts.iter().any(|b| b.wave);
        struck |= hit(&w.events, 1);
    }
    assert!((3.5..5.5).contains(&top) && wave && struck, "{top} {wave} {struck}");
    assert!(w.fighters[0].grounded && w.bolts.is_empty());
    // Past the edge it does not throw itself down.
    let mut w = ball_at(4.0);
    let edge = w.fighters[0].arena.radius;
    (w.fighters[0].pos, w.fighters[0].grounded, w.fighters[0].action) = (Vec3::new(-edge - 3.0, -1.0, 0.0), false, Action::Air);
    for i in 0..60 {
        w.step([press(if i < 2 { b::JUMP | b::SPECIAL } else { 0 }), NONE]);
        assert!(w.fighters[0].vel.y > -0.4);
    }
    assert_eq!(w.fighters[0].action, Action::Helpless);
}

#[test]
fn a_wound_up_roll_is_faster() {
    let far = |held: usize| {
        let mut w = ball_at(1.0);
        w.fighters[1].pos = Vec3::new(9.0, 0.0, 0.0);
        w.fighters[0].pos = Vec3::ZERO;
        let mut top = 0.0f32;
        for i in 0..held + 40 {
            let on = if i < held { b::SPECIAL | b::DOWN } else { 0 };
            w.step([Input::new(Vec2::ZERO, Vec2::ZERO, on), NONE]);
            top = top.max(flat(w.fighters[0].vel).length());
        }
        top
    };
    let (tap, held) = (far(2), far(60));
    assert!(tap > 0.1 && held > tap * 1.5, "{tap} {held}");
}

#[test]
fn it_rolls_to_the_edge_and_not_over_it() {
    let mut w = level(World::new([Kind::Ball, Kind::Third]));
    run(&mut w, 30, |_| [NONE; 2]);
    let edge = w.fighters[0].arena.radius;
    w.fighters[0].pos = Vec3::new(edge - 1.5, 0.0, 0.0);
    w.fighters[1].pos = Vec3::new(-edge + 1.0, 0.0, 0.0);
    w.fighters[0].energy = 60.0;
    run(&mut w, 2, |_| [NONE; 2]);
    for i in 0..60 {
        w.step([
            toward(if i < 4 { 1.0 } else { 0.0 }, 0.0, if i == 3 { b::SPECIAL } else { 0 }),
            NONE,
        ]);
        assert!(w.fighters[0].pos.y > -0.1, "off the edge on {i}");
    }
}

#[test]
fn the_remote_reaches_only_so_far() {
    use dreamland_fight::ball::signal;
    let mut w = level(World::new([Kind::Ball, Kind::Third]));
    let edge = w.fighters[0].arena.radius;
    assert_eq!(signal(&w.fighters[0]), 1.0);
    let f = &mut w.fighters[0];
    (f.pos, f.grounded, f.action, f.energy) = (Vec3::new(edge + 9.0, 1.0, 0.0), false, Action::Air, 60.0);
    assert_eq!(signal(f), 0.0);
    // Nothing happens out there, and nothing is spent.
    let mut there = w.clone();
    run(&mut there, 6, |i| [press(if i == 0 { b::SPECIAL } else { 0 }), NONE]);
    assert_eq!((there.fighters[0].action, there.fighters[0].energy), (Action::Air, 60.0));
    // But the way back always works.
    run(&mut w, 6, |i| [press(b::JUMP | if i == 1 { b::SPECIAL } else { 0 }), NONE]);
    assert!(
        matches!(w.fighters[0].action, Action::Attack { m: Move::Rise, .. }),
        "{:?}",
        w.fighters[0].action
    );
}

/// Whoever stands on a foot does not skate on it, and nothing goes through the floor. The spinning sweep turns
/// on its foot, so that one may move.
#[test]
fn feet_stay_where_they_are_put() {
    use Move::*;
    use dreamland_fight::data::Spot;
    use dreamland_fight::skeleton::Bone;
    for (kind, m) in [Kind::Third, Kind::Robot, Kind::Ball].into_iter().flat_map(|k| {
        [
            Jab1,
            Jab2,
            Jab3,
            ForwardTilt,
            UpTilt,
            DownTilt,
            ForwardSmash,
            UpSmash,
            DownSmash,
            DashAttack,
        ]
        .map(|m| (k, m))
    }) {
        let mut w = open([kind; 2]);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 900.0);
        for _ in 0..30 {
            w.step([NONE; 2]);
        }
        let f = &mut w.fighters[0];
        (f.action, f.frame, f.hit_groups) = (Action::Attack { m, air: false }, 0, 0);
        // The round one is stretched, and its feet with it.
        let deep = if kind == Kind::Ball { 0.03 } else { 0.02 };
        let (mut slid, mut last) = (0.0, None);
        let ball = match kind {
            Kind::Robot => Vec3::new(0.0, -0.13, 0.30),
            Kind::Ball => Vec3::new(0.0, -0.08, 0.08),
            _ => Vec3::new(0.0, -0.078, 0.138),
        };
        // Whoever goes round on the spot, and whoever rolls.
        let round = matches!(
            (kind, m),
            (_, DownSmash) | (Kind::Robot | Kind::Ball, DownTilt) | (Kind::Ball, DashAttack)
        );
        for _ in 0..60 {
            w.step([NONE; 2]);
            let f = &w.fighters[0];
            // The ball of each foot.
            let [front, back] = [Bone::FootL, Bone::FootR].map(|b| f.body.spot(Spot::Near(b, ball), f.pos, false).0);
            assert!(
                front.y > -deep && back.y > -deep,
                "{kind:?} {m:?} {} {} {}",
                f.frame,
                front.y,
                back.y
            );
            if let Some(l) = last.replace(front)
                && l.y < 0.02
                && front.y < 0.02
            {
                slid += (front - l).with_y(0.0).length();
            }
        }
        assert!(slid < 0.12 || round && slid < 1.0, "{kind:?} {m:?} slides {slid}");
    }
}

#[test]
fn lunges_land_on_the_front_foot_and_bring_the_back_foot_through() {
    use dreamland_fight::data::Spot;
    use dreamland_fight::skeleton::Bone;
    for m in [Move::Jab2, Move::Jab3, Move::ForwardSmash] {
        let mut w = open([Kind::Third; 2]);
        for _ in 0..60 {
            w.step([NONE; 2]);
        }
        w.fighters[0].set(Action::Attack { m, air: false });
        let hit = move_data(Kind::Third, m).unwrap().hits[0].frames.0;
        let mut plant = None;
        let mut lifted = false;
        for _ in 0..hit + 5 {
            w.step([NONE; 2]);
            let f = &w.fighters[0];
            if f.frame >= hit {
                let [front, back] =
                    [Bone::FootL, Bone::FootR].map(|b| f.body.spot(Spot::Near(b, Vec3::new(0.0, -pose::SOLE, pose::BALL)), f.pos, false).0);
                assert!(
                    front.y < 0.03 && front.distance(*plant.get_or_insert(front)) < 0.04,
                    "{m:?} {} {front}",
                    f.frame
                );
                lifted |= back.y > 0.08;
            }
        }
        assert!(lifted, "{m:?}");
    }
}

/// Hands stay where somebody could hold them: in front of the chest or beside it, never flung out behind his
/// back, and they do not flap to and fro. Discharge throws both arms open, so it may go a little further.
#[test]
fn arms_are_not_flung_behind() {
    use Move::*;
    use dreamland_fight::data::Spot;
    use dreamland_fight::skeleton::Bone;
    let ground = [
        Jab1,
        Jab2,
        Jab3,
        ForwardTilt,
        UpTilt,
        DownTilt,
        ForwardSmash,
        UpSmash,
        DownSmash,
        DashAttack,
        Bolt,
        Discharge,
    ];
    let air = [Nair, Fair, Bair, Uair, Dair];
    for (m, high) in ground.map(|m| (m, false)).into_iter().chain(air.map(|m| (m, true))) {
        let mut w = open([Kind::Third; 2]);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 900.0);
        let f = &mut w.fighters[0];
        if high {
            (f.pos.y, f.grounded, f.action) = (20.0, false, Action::Air);
        }
        for _ in 0..30 {
            w.step([NONE; 2]);
        }
        let f = &mut w.fighters[0];
        (f.action, f.frame, f.hit_groups) = (Action::Attack { m, air: high }, 0, 0);
        let (mut last, mut speed, mut turns) = ([Vec3::ZERO; 2], [Vec3::ZERO; 2], [0; 2]);
        for i in 0..50 {
            w.step([NONE; 2]);
            let f = &w.fighters[0];
            let at = |s| f.body.spot(s, f.pos, false).0;
            let chest = at(Spot::On(Bone::Spine3));
            let [right, up, ahead] = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| (at(Spot::Near(Bone::Spine3, a)) - chest).normalize());
            for (s, bone) in [Bone::HandL, Bone::HandR].into_iter().enumerate() {
                let d = at(Spot::On(bone)) - chest;
                let hand = Vec3::new(d.dot(right), d.dot(up), d.dot(ahead));
                assert!(hand.z > if m == Discharge { -0.2 } else { -0.12 }, "{m:?} {} {hand}", f.frame);
                let v = hand - last[s];
                if i > 1 && v.length() > 0.02 && speed[s].length() > 0.02 && v.dot(speed[s]) < 0.0 {
                    turns[s] += 1;
                }
                (last[s], speed[s]) = (hand, v);
            }
        }
        assert!(turns.iter().all(|t| *t <= 3), "{m:?} {turns:?}");
    }
}

/// The up tilt is two hits, and whoever is caught by the first is there for the second, in front or behind.
#[test]
fn the_up_tilt_hits_twice() {
    for kind in Kind::ALL {
        for (gap, percent) in [(0.6, 0.0), (0.9, 0.0), (0.6, 90.0), (0.9, 90.0), (-0.6, 0.0), (-0.9, 90.0)] {
            let mut w = open([Kind::Third, kind]);
            for _ in 0..30 {
                w.step([NONE; 2]);
            }
            let ahead = w.fighters[0].facing;
            w.fighters[1].pos = w.fighters[0].pos + Vec3::new(ahead.x, 0.0, ahead.y) * gap;
            w.fighters[1].percent = percent;
            let f = &mut w.fighters[0];
            (f.action, f.frame, f.hit_groups) = (
                Action::Attack {
                    m: Move::UpTilt,
                    air: false,
                },
                0,
                0,
            );
            let (mut hits, mut last) = (0, percent);
            for _ in 0..50 {
                w.step([NONE; 2]);
                let now = w.fighters[1].percent;
                hits += i32::from(now > last);
                last = now;
            }
            assert_eq!(hits, 2, "{kind:?} at {gap} with {percent}");
        }
    }
}

/// Knees and elbows fold one way only, whoever it is and whatever they do.
#[test]
fn joints_never_bend_backwards() {
    use dreamland_fight::data::Spot;
    use dreamland_fight::skeleton::Bone::*;
    for kind in Kind::ALL {
        let arms = matches!(kind, Kind::Third | Kind::Ball);
        let limbs = [
            (ThighL, CalfL, FootL, -1.0),
            (ThighR, CalfR, FootR, -1.0),
            (UpperArmL, LowerArmL, HandL, 1.0),
            (UpperArmR, LowerArmR, HandR, 1.0),
        ];
        for seed in 0..8 {
            let mut w = World::new([kind, Kind::ALL[seed as usize % Kind::ALL.len()]]);
            let mut bots = [0, 1].map(|i| Bot::new(Level::Hard, seed * 4 + i));
            for _ in 0..1800 {
                let inputs = [0, 1].map(|i| bots[i].act(&w, i));
                w.step(inputs);
                let f = &w.fighters[0];
                for (upper, lower, end, way) in limbs.into_iter().take(if arms { 4 } else { 2 }) {
                    let at = |s| f.body.spot(s, f.pos, false).0;
                    let (a, b, c) = (at(Spot::On(upper)), at(Spot::On(lower)), at(Spot::On(end)));
                    let (first, second) = ((b - a).normalize(), (c - b).normalize());
                    let front = (at(Spot::Near(upper, Vec3::Z * 0.1)) - a).normalize();
                    let fold = (second - first * first.dot(second)).dot(front) * way;
                    assert!(fold > -0.12, "{kind:?} {:?} {} {upper:?} {fold}", f.action, f.frame);
                }
            }
        }
    }
}

/// A roll that leaves the stage in the air ends there, and there is a way back.
#[test]
fn a_roll_over_the_edge_can_be_saved() {
    for m in [Move::Rush, Move::Discharge] {
        let mut w = World::new([Kind::Ball, Kind::Robot]);
        for _ in 0..30 {
            w.step([NONE; 2]);
        }
        let f = &mut w.fighters[0];
        let edge = f.arena.radius;
        f.pos = Vec3::new(0.0, 1.0, edge - 0.6);
        f.facing = Vec2::Y;
        f.grounded = false;
        f.vel = Vec3::new(0.0, 0.0, 0.17);
        f.energy = 80.0;
        (f.action, f.frame) = (Action::Attack { m, air: true }, 12);
        let mut free = None;
        for _ in 0..30 {
            w.step([NONE; 2]);
            let f = &w.fighters[0];
            if free.is_none() && f.action == Action::Air {
                free = Some(f.pos);
            }
        }
        let at = free.unwrap_or_else(|| panic!("{m:?} never ends"));
        assert!(at.y > -1.0 && at.z > edge, "{m:?} ends at {at}");
    }
}

/// Holding a shield with so much of it left, and somebody far away.
fn behind_a_shield(kind: Kind, left: f32) -> World {
    let mut w = World::new([kind, Kind::Third]);
    for _ in 0..30 {
        let f = &mut w.fighters[0];
        f.shield = left;
        if !f.grounded || !f.shielding() {
            (f.pos.y, f.vel, f.grounded, f.action) = (0.0, Vec3::ZERO, true, Action::Shield);
        }
        w.step([press(b::SHIELD), Input::default()]);
    }
    assert!(w.fighters[0].shielding(), "{kind:?} {:?}", w.fighters[0].action);
    w
}

/// As in Ultimate: a whole shield covers all of a fighter and is not much more than that, and a worn one does not.
#[test]
fn a_shield_fits_who_holds_it() {
    for kind in Kind::ALL {
        let out = |left: f32| {
            let w = behind_a_shield(kind, left);
            let f = &w.fighters[0];
            let (at, r) = f.bubble().unwrap();
            let ends = f
                .body
                .hurtboxes(kind, f.pos)
                .flat_map(|h| [h.a, h.b].map(|p| p.distance(at) + h.half.max_element()));
            ends.fold(0.0, f32::max) - r
        };
        let whole = out(50.0);
        assert!((-0.20..=0.0).contains(&whole), "{kind:?}: {whole} m out of a whole shield");
        assert!(out(12.0) > 0.25, "{kind:?} is still covered by next to nothing");
    }
}

/// A blow meets the shield before the body, and a worn shield lets one past.
#[test]
fn a_worn_shield_can_be_poked() {
    let kick = |left: f32| {
        let mut w = behind_a_shield(Kind::Third, left);
        let (at, face) = (w.fighters[0].pos, w.fighters[0].facing);
        let f = &mut w.fighters[1];
        f.pos = at + Vec3::new(face.x, 0.0, face.y) * 1.2;
        (f.prev, f.facing) = (f.pos, -face);
        for i in 0..40 {
            w.step([
                press(b::SHIELD),
                Input::new(Vec2::ZERO, Vec2::ZERO, if i == 10 { b::ATTACK } else { 0 }),
            ]);
            if let Some(e) = w
                .events
                .iter()
                .find(|e| matches!(e, Event::Block { who: 0, .. } | Event::Hit { by: 1, .. }))
            {
                return Some(matches!(e, Event::Block { .. }));
            }
        }
        None
    };
    assert_eq!(kick(50.0), Some(true));
    assert_eq!(kick(4.0), Some(false));
}
