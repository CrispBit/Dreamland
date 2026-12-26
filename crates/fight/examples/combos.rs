//! What links into what: for each first hit, search for a second one that lands before the victim
//! can act again. Also how long everyone stays in the air.
//!
//!   ./dev cargo run --release -p dreamland-fight --example combos

use dreamland_fight::fighter::flat;
use dreamland_fight::{Action, Event, Input, Kind, Move, World, button as b};
use glam::{Vec2, Vec3};

const DAMAGE: [f32; 6] = [0.0, 20.0, 40.0, 60.0, 80.0, 110.0];

fn stunned(w: &World) -> bool {
    matches!(w.fighters[1].action, Action::Hurt { frames, .. } if w.fighters[1].frame < frames)
}

fn press(stick: Vec2, c: Vec2, buttons: u8) -> Input {
    Input::new(stick, c, buttons)
}

/// Chase for `wait` frames, then attack. True if that hits in time.
fn follow(w: &World, jump: u32, wait: u32, last: (Vec2, u8)) -> bool {
    let mut w = w.clone();
    for i in 0..70 {
        if !stunned(&w) {
            return false;
        }
        let to = flat(w.fighters[1].pos - w.fighters[0].pos);
        let stick = if to.length() > 0.5 { to.normalize() } else { Vec2::ZERO };
        let mut buttons = if i < jump { b::JUMP } else { 0 };
        let mut c = Vec2::ZERO;
        if i == wait {
            (c, buttons) = (last.0, buttons | last.1);
        }
        w.step([press(stick, c, buttons), Input::default()]);
        if w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. } | Event::Grab { .. })) {
            return true;
        }
    }
    false
}

/// How a first hit went: `None` if it missed, else whether a second one lands in time, and how many
/// frames sooner than the victim the attacker can act.
fn links(victim: Kind, m: Move, percent: f32) -> Option<(bool, i32)> {
    // Aerials are tried from a few heights, falling.
    let air = matches!(m, Move::Nair | Move::Uair | Move::Dair | Move::Fair);
    let heights: &[f32] = if air { &[0.5, 0.8, 1.2, 1.7, 2.3, 3.0] } else { &[0.0] };
    heights.iter().filter_map(|h| links_from(victim, m, percent, *h)).max()
}

fn links_from(victim: Kind, m: Move, percent: f32, height: f32) -> Option<(bool, i32)> {
    let mut w = World::new([Kind::Third, victim]);
    let air = height > 0.0;
    w.fighters[0].pos = Vec3::new(0.0, height, 0.0);
    w.fighters[1].pos = Vec3::new(if m == Move::Dair { 0.5 } else { 0.95 }, 0.0, 0.0);
    w.fighters[0].facing = Vec2::X;
    w.fighters[1].facing = Vec2::NEG_X;
    w.fighters[1].percent = percent;
    w.fighters[0].grounded = !air;
    w.fighters[0].action = Action::Attack { m, air };
    let mut landed = false;
    for _ in 0..40 {
        // Cancel the landing, as a player would.
        let i = if air && w.fighters[0].pos.y < 0.5 { b::SHIELD } else { 0 };
        w.step([press(Vec2::ZERO, Vec2::ZERO, i), Input::default()]);
        landed |= w.events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. }));
        if landed && w.fighters[1].hitlag == 0 {
            break;
        }
    }
    if !landed {
        return None;
    }
    let ends = [
        (Vec2::ZERO, b::ATTACK),
        (Vec2::Y, 0),
        (Vec2::X, 0),
        (Vec2::ZERO, b::GRAB),
        (Vec2::ZERO, b::SPECIAL),
    ];
    // The buttons act as soon as the first move lets them, so also try pressing late.
    let linked = (0..60)
        .step_by(2)
        .any(|wait| [0, 3, 14, 40].iter().any(|jump| ends.iter().any(|e| follow(&w, *jump, wait, *e))));
    // Mash jump until something comes out.
    let mut ahead = match w.fighters[1].action {
        Action::Hurt { frames, .. } => frames as i32,
        _ => 0,
    };
    for i in 0..80 {
        w.step([
            press(Vec2::ZERO, Vec2::ZERO, if i % 2 == 0 { b::JUMP } else { 0 }),
            Input::default(),
        ]);
        if matches!(w.fighters[0].action, Action::JumpSquat { .. }) || w.fighters[0].flip != 0 {
            break;
        }
        ahead -= 1;
    }
    Some((linked, ahead))
}

fn main() {
    println!("second hits that land in time, and frames of advantage, at {DAMAGE:?} percent");
    for victim in [Kind::Third, Kind::Robot, Kind::Flyer] {
        let mut all = 0;
        for m in [
            Move::Jab3,
            Move::ForwardTilt,
            Move::UpTilt,
            Move::DownTilt,
            Move::DashAttack,
            Move::Nair,
            Move::Fair,
            Move::Uair,
            Move::Dair,
            Move::Rush,
        ] {
            let row: Vec<_> = DAMAGE.iter().map(|p| links(victim, m, *p)).collect();
            all += row.iter().flatten().filter(|x| x.0).count();
            let row: String = row
                .iter()
                .map(|x| {
                    x.map_or("  miss  ".into(), |(yes, by)| {
                        format!(" {}({by:+3})", if yes { "yes" } else { " - " })
                    })
                })
                .collect();
            println!("  {victim:?} {m:?}: {row}");
        }
        println!("{victim:?}: {all} of 60");
    }
    for kind in [Kind::Third, Kind::Robot] {
        for (name, hold, fast) in [("short", 2, false), ("full", 12, false), ("full, fast fall", 12, true)] {
            let mut w = World::new([kind, Kind::Third]);
            let (mut air, mut top, mut down) = (0, 0f32, false);
            for i in 0..140 {
                let f = &w.fighters[0];
                let drop = fast && !f.grounded && f.vel.y < 0.0 && !down;
                down |= drop;
                w.step([
                    press(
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
