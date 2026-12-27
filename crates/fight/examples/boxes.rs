//! Where every hitbox and grab is while it is out, seen from the one who throws it: ahead (+) and behind
//! (-), low and high, and the furthest its end goes in one frame. `boxes [robot|flyer|ball]`
use dreamland_fight::{Action, Input, Kind, Move, Vec3, World, data};

fn main() {
    let kind = match std::env::args().nth(1).as_deref() {
        Some("robot") => Kind::Robot,
        Some("flyer") => Kind::Flyer,
        Some("ball") => Kind::Ball,
        _ => Kind::Third,
    };
    let mut rows = vec![];
    for m in [
        Move::Jab1,
        Move::Jab2,
        Move::Jab3,
        Move::DashAttack,
        Move::ForwardTilt,
        Move::UpTilt,
        Move::DownTilt,
        Move::ForwardSmash,
        Move::UpSmash,
        Move::DownSmash,
        Move::Nair,
        Move::Fair,
        Move::Bair,
        Move::Uair,
        Move::Dair,
        Move::Bolt,
        Move::Rush,
        Move::Rise,
        Move::Discharge,
        Move::SkySpin,
        Move::SkyLance,
        Move::SkyArc,
        Move::SkyDrop,
    ] {
        let air = matches!(m, Move::Nair | Move::Fair | Move::Bair | Move::Uair | Move::Dair) || m.sky();
        rows.push((format!("{m:?}"), Action::Attack { m, air }, air));
    }
    if kind == Kind::Third || kind == Kind::Ball {
        rows.push(("Grab".into(), Action::Grab, false));
    }
    for (name, action, air) in rows {
        let mut w = World::new([kind, Kind::Third]);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 900.0);
        let still = Input::default();
        for _ in 0..200 {
            w.step([still; 2]);
            if w.fighters[0].action == Action::Idle {
                break;
            }
        }
        for _ in 0..20 {
            w.step([still; 2]);
        }
        let f = &mut w.fighters[0];
        if air {
            f.pos.y = 20.0;
            f.grounded = false;
            f.action = Action::Air;
            f.frame = 5;
        }
        for _ in 0..if air { 6 } else { 0 } {
            w.step([still; 2]);
        }
        let f = &mut w.fighters[0];
        f.action = action;
        f.frame = 0;
        f.hit_groups = 0;
        let mut last: Option<Vec3> = None;
        let mut out = vec![];
        for _ in 0..60 {
            w.step([still; 2]);
            let f = &w.fighters[0];
            if f.action != action {
                break;
            }
            let dir = Vec3::new(f.facing.x, 0.0, f.facing.y);
            let mut boxes: Vec<([Vec3; 2], f32)> = World::live_hits(f).map(|l| (l.now, l.hit.radius)).collect();
            boxes.extend(World::live_grab(f).map(|g| (g, data::GRAB_RADIUS)));
            if boxes.is_empty() {
                last = None;
                continue;
            }
            let ends = boxes.iter().flat_map(|(e, r)| e.map(|p| ((p - f.pos).dot(dir), p.y - f.pos.y, *r)));
            let (mut a, mut b, mut lo, mut hi) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for (z, y, r) in ends {
                a = a.min(z - r);
                b = b.max(z + r);
                lo = lo.min(y - r);
                hi = hi.max(y + r);
            }
            let end = boxes[0].0[1] - f.pos;
            out.push((f.frame, a, b, lo, hi, last.map_or(0.0, |l| (end - l).length())));
            last = Some(end);
        }
        let s: Vec<String> = out
            .iter()
            .take(7)
            .map(|(n, a, b, lo, hi, by)| format!("{n}: {a:+.2}..{b:+.2} h{lo:.1}-{hi:.1} {by:.2}"))
            .collect();
        println!("{name:13} {}", s.join(" | "));
    }
}
