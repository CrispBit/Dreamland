//! Someone walking about, dressed up as a fighter so the same animation code can show them.

use bevy::prelude::*;
use dreamland_engine::level::walk::Walker;
use dreamland_fight::{Action, Fighter, Kind};

pub fn fighter(w: &Walker, time: u32) -> Fighter {
    let mut f = Fighter::new(Kind::Third, w.pos, w.facing);
    f.vel = w.vel / 60.0;
    f.grounded = w.grounded;
    if let Some(g) = w.grip {
        f.action = match g.climb {
            Some(_) => Action::Climb { from: g.from, to: g.to },
            None => Action::Ledge,
        };
        f.frame = g.climb.unwrap_or(g.age) as u16;
        return f;
    }
    let speed = w.vel.xz().length();
    f.action = match () {
        _ if w.wings.on => Action::Fly,
        _ if !w.grounded && w.air > 3 => Action::Air,
        _ if speed > 3.4 => Action::Run,
        _ if speed > 0.4 => Action::Walk,
        _ => Action::Idle,
    };
    f.grounded |= !matches!(f.action, Action::Air | Action::Fly);
    f.frame = time as u16;
    if f.action == Action::Air
        && let Some(frame) = w.second_jump()
    {
        f.flip = 1;
        f.frame = frame.min(u16::MAX as u32) as u16;
    }
    f
}

/// The levels the story happens in. These are about the files as they are, so they need them.
#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_engine::level::Level;
    use dreamland_engine::level::live::Live;
    use dreamland_engine::level::part::Item;

    fn level(name: &str) -> Level {
        Level::read(name).unwrap()
    }

    fn fall(l: &Level, at: Vec3) -> Walker {
        let mut w = Walker::new(at, Vec2::Y);
        w.grounded = false;
        for _ in 0..120 {
            w.step(l, Vec2::ZERO, false, false);
        }
        w
    }

    #[test]
    fn spots_can_be_stood_on() {
        let l = level("outside");
        for s in ["start", "shaft", "top", "porch", "yard", "boxes"] {
            let p = l.spot(s);
            let w = fall(&l, p + Vec3::Y * 0.5);
            assert!(w.grounded && (w.pos - p).length() < 0.1, "{s}: {p} fell to {}", w.pos);
        }
        let key = l.things.iter().find(|t| t.part::<Item>().is_some()).unwrap();
        assert!(fall(&l, key.pos + Vec3::Y * 0.2).grounded);
    }

    #[test]
    fn the_key_needs_the_second_jump() {
        let l = level("outside");
        let top = |double: bool| {
            let mut w = fall(&l, l.spot("start"));
            let mut y: f32 = -99.0;
            for i in 0..90 {
                w.step(&l, Vec2::ZERO, i == 0 || (double && i == 24), true);
                if i == 35 {
                    let f = fighter(&w, 500);
                    assert_eq!(f.flip, i8::from(double));
                    if double {
                        assert_eq!(f.frame, 11);
                    }
                }
                y = y.max(w.pos.y);
            }
            y - l.spot("start").y
        };
        let (one, two) = (top(false), top(true));
        // The last crate is 2.9 m above the one before it.
        assert!(one > 1.5 && one < 2.5, "{one}");
        assert!(two > 3.1, "{two}");
        // And hanging from it would skip that.
        let key = l.things.iter().find(|t| t.part::<Item>().is_some()).unwrap().pos;
        let under = l.solid().filter(|s| match &s.shape {
            dreamland_engine::level::Shape::Box(lo, hi) => {
                key.xz().cmpgt(lo.xz()).all() && key.xz().cmplt(hi.xz()).all() && hi.y < key.y + 0.1
            }
            _ => false,
        });
        let top = |s: &dreamland_engine::level::Solid| match &s.shape {
            dreamland_engine::level::Shape::Box(_, hi) => hi.y,
            _ => f32::MIN,
        };
        let crate_ = under.max_by(|a, b| top(a).total_cmp(&top(b))).unwrap();
        assert!(!crate_.ledge, "{} can be hung from", crate_.name);
    }

    /// Nor must flying: every way there is, up and down on the way, and there is always ground below.
    #[test]
    fn nobody_flies_out_of_the_yard() {
        use dreamland_engine::level::walk::Wings;
        let l = level("outside");
        for way in 0..48 {
            for wave in [60, 140, 400] {
                let mut w = Walker::new(l.spot("yard") + Vec3::Y * 2.0, Vec2::Y);
                w.grounded = false;
                w.wings = Wings {
                    on: true,
                    ..crate::story::wings()
                };
                for t in 0..1200 {
                    let a = (way as f32 + (t / 400) as f32 * 5.3) / 48.0 * std::f32::consts::TAU;
                    w.wings.sink = t % wave > wave * 2 / 3;
                    w.step(&l, Vec2::from_angle(a), t % 30 == 0, !w.wings.sink);
                    // On foot again, the walls hold him as they always have.
                    if !w.wings.on {
                        break;
                    }
                    let inside = w.pos.x.abs() < 25.1 && w.pos.z < 55.1 && (-6.2..8.9).contains(&w.pos.y);
                    assert!(inside, "{way} {wave} {t}: {}", w.pos);
                }
            }
        }
    }

    /// Climbing must not open a way out of the yard: run, jump and hang everywhere.
    #[test]
    fn nobody_climbs_out_of_the_yard() {
        let l = level("outside");
        std::thread::scope(|s| {
            for way in 0..16 {
                let l = &l;
                s.spawn(move || {
                    for rhythm in 14..34 {
                        let mut w = Walker::new(l.spot("yard"), Vec2::Y);
                        let mut stood = vec![];
                        for t in 0..900 {
                            let a = (way as f32 + (t / 150) as f32 * 0.37) / 16.0 * std::f32::consts::TAU;
                            w.step(l, Vec2::from_angle(a), t % rhythm == 0, t % rhythm < 12);
                            if w.grounded && w.air == 0 && stood.last().is_none_or(|q: &Vec3| q.distance(w.pos) > 3.0) {
                                stood.push(w.pos);
                            }
                        }
                        let p = w.pos;
                        assert!(
                            p.y > -7.0 && p.x.abs() < 26.0 && p.z > -30.0,
                            "out to {p}: {way}, {rhythm} by {:.0?}",
                            &stood[stood.len().saturating_sub(5)..]
                        );
                    }
                });
            }
        });
    }

    #[test]
    fn hills_can_be_walked_over() {
        let l = level("outside");
        let mut w = fall(&l, l.spot("boxes") + Vec3::new(2.5, 0.5, -5.5));
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        // Up the path to the cliff, over the rise in the middle of it.
        for _ in 0..300 {
            w.step(&l, Vec2::new(-0.12, -1.0).normalize(), false, false);
            assert!(w.grounded, "lost the ground at {}", w.pos);
            if let Some(h) = l.floor(w.pos) {
                assert!(w.pos.y > h - 0.01, "sank into it at {}", w.pos);
            }
            (low, high) = (low.min(w.pos.y), high.max(w.pos.y));
        }
        assert!(w.pos.z < 22.0, "stopped at {}", w.pos);
        assert!(high - low > 0.5, "{low} to {high} is flat");
    }

    #[test]
    fn the_training_ground_is_level() {
        // Fights there happen on a flat floor.
        let l = level("outside");
        for i in 0..400 {
            let p = Vec2::from_angle(i as f32) * (crate::story::YARD * (i as f32 / 400.0).sqrt());
            let h = l.floor(Vec3::new(p.x, 0.3, p.y)).unwrap();
            assert!(h.abs() < 0.04, "{h} at {p}");
        }
    }

    #[test]
    fn walls_stop_you() {
        let l = level("lab");
        let mut w = Walker::new(Vec3::new(0.0, 0.0, 2.0), Vec2::Y);
        for _ in 0..300 {
            w.step(&l, Vec2::new(0.4, 0.9), false, false);
        }
        assert!(w.pos.z < 4.2 && w.pos.x < 5.7 && w.pos.y.abs() < 0.01, "{}", w.pos);
    }

    /// Run and jump at every wall in every rhythm: the shut laboratory keeps you in.
    #[test]
    fn nobody_leaves_before_the_door_opens() {
        let l = level("lab");
        for way in 0..16 {
            for rhythm in 14..34 {
                let a = way as f32 / 16.0 * std::f32::consts::TAU;
                let mut w = Walker::new(Vec3::new(0.0, 0.0, 1.5), Vec2::Y);
                for t in 0..400 {
                    w.step(&l, Vec2::new(a.cos(), a.sin()), t % rhythm == 0, t % rhythm < 12);
                }
                assert!(
                    w.pos.y > -0.1 && w.pos.y < 3.6 && w.pos.x > -6.5,
                    "got out to {} going {way}, {rhythm}",
                    w.pos
                );
            }
        }
    }

    #[test]
    fn the_open_door_lets_you_through() {
        let mut live = Live::new(level("lab"));
        live.tell("lab");
        for _ in 0..80 {
            live.step(Vec3::ZERO);
        }
        let mut w = Walker::new(Vec3::new(-3.0, 0.0, 0.0), Vec2::NEG_X);
        for _ in 0..80 {
            w.step(&live.level, Vec2::NEG_X, false, false);
        }
        assert!(w.pos.x < -6.0);
    }

    /// Every level there is, the examples too.
    #[test]
    fn all_levels_are_sound() {
        let all = dreamland_engine::level::load::all();
        assert!(all.len() >= 2);
        for name in all {
            let l = level(&name);
            assert_eq!(l.check(), Vec::<String>::new(), "{name}");
            if l.stage().is_some() {
                crate::arena::of(&l).unwrap();
            }
        }
    }
}
