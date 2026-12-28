//! How well each fighter's shield fits: the smallest ball around everything that can be hit while it holds one,
//! next to the one in its data file, and how much of the shield can be gone before something looks out.
use dreamland_fight::{Action, Input, Kind, Vec3, World, button, data};

fn main() {
    for kind in Kind::ALL {
        for stun in [false, true] {
            let mut w = World::new([kind, Kind::Third]);
            w.fighters[1].pos = Vec3::new(0.0, 0.0, 900.0);
            let f = &mut w.fighters[0];
            (f.pos.y, f.grounded, f.action) = (0.0, true, Action::Idle);
            for i in 0..90 {
                w.step([
                    Input {
                        buttons: if i > 40 { button::SHIELD } else { 0 },
                        ..Input::default()
                    },
                    Input::default(),
                ]);
                let f = &mut w.fighters[0];
                f.shield = 50.0;
                if stun && i > 60 {
                    f.action = Action::ShieldStun { frames: 60 };
                }
            }
            let f = &w.fighters[0];
            let ends: Vec<(Vec3, f32)> = f
                .body
                .hurtboxes(kind, f.pos)
                .flat_map(|h| [h.a, h.b].map(|p| (p, h.half.max_element())))
                .collect();
            let far = |c: Vec3| {
                ends.iter()
                    .map(|(p, r)| (p.distance(c) + r, *p))
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap()
            };
            let mut c = f.centre();
            for i in 1..4000 {
                c += (far(c).1 - c) / (i + 1) as f32;
            }
            let ahead = Vec3::new(f.facing.x, 0.0, f.facing.y);
            let Some((at, r)) = f.bubble() else {
                println!("{kind:?} holds no shield, but {:?}", f.action);
                continue;
            };
            let show = |c: Vec3| format!("{:5.2} ahead {:5.2} up", (c - f.pos).dot(ahead), c.y);
            let least = far(at).0 / data::shield(kind).1;
            println!(
                "{kind:?} {:7} fits {} radius {:.2}   has {} radius {r:.2}, reached {:.2}: something shows below {:3.0} % health",
                if stun { "struck" } else { "" },
                show(c),
                far(c).0,
                show(at),
                far(at).0,
                (least - 0.15) / 0.85 * 100.0,
            );
        }
    }
}
