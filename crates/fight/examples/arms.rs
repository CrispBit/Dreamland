//! What the third's arms do in each attack, seen from his chest, to find what looks wrong: hands behind his
//! back or inside him, elbows bent the wrong way, and hands that wobble. `arms long` prints every frame.
use dreamland_fight::skeleton::Bone;
use dreamland_fight::{Action, Input, Kind, Move, Vec3, World, data::Spot};

fn main() {
    use Move::*;
    let long = std::env::args().nth(1).is_some();
    let ground = [
        Jab1,
        Jab2,
        Jab3,
        DashAttack,
        ForwardTilt,
        UpTilt,
        DownTilt,
        ForwardSmash,
        UpSmash,
        DownSmash,
        Bolt,
        Discharge,
    ];
    let air = [Nair, Fair, Bair, Uair, Dair];
    let mut rows: Vec<(String, Action, bool)> = vec![];
    rows.extend(ground.map(|m| (format!("{m:?}"), Action::Attack { m, air: false }, false)));
    rows.extend(air.map(|m| (format!("{m:?}"), Action::Attack { m, air: true }, true)));
    rows.push(("Grab".into(), Action::Grab, false));
    rows.push(("Air".into(), Action::Air, true));
    for (name, action, high) in rows {
        let mut w = World::new([Kind::Third, Kind::Third]);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 900.0);
        let still = Input::default();
        for _ in 0..220 {
            w.step([still; 2]);
        }
        if high {
            let f = &mut w.fighters[0];
            (f.pos.y, f.grounded, f.action, f.frame) = (20.0, false, Action::Air, 5);
            for _ in 0..12 {
                w.step([still; 2]);
            }
        }
        let f = &mut w.fighters[0];
        (f.action, f.frame, f.hit_groups) = (action, 0, 0);
        let mut last: Option<[Vec3; 2]> = None;
        let mut before = [Vec3::ZERO; 2];
        // Furthest behind, frames there, frames inside, and turns back at some speed.
        let (mut back, mut behind, mut inside, mut turns, mut fast) = ([9.0f32; 2], [0; 2], [0; 2], [0; 2], [0.0f32; 2]);
        for i in 0..55 {
            w.step([still; 2]);
            let f = &w.fighters[0];
            let at = |s: Spot| f.body.spot(s, f.pos, false).0;
            let c = at(Spot::On(Bone::Spine3));
            let axes = [Vec3::X, Vec3::Y, Vec3::NEG_Z].map(|a| (at(Spot::Near(Bone::Spine3, Vec3::new(a.x, a.y, -a.z))) - c).normalize());
            let local = |p: Vec3| Vec3::new((p - c).dot(axes[0]), (p - c).dot(axes[1]), (p - c).dot(axes[2]));
            let hands = [Bone::HandL, Bone::HandR].map(|b| local(at(Spot::On(b))));
            let elbows = [Bone::LowerArmL, Bone::LowerArmR].map(|b| local(at(Spot::On(b))));
            let mut line = format!("{name} {i:2} ");
            for s in 0..2 {
                let (h, e) = (hands[s], elbows[s]);
                back[s] = back[s].min(h.z);
                behind[s] += u32::from(h.z < -0.12);
                inside[s] += u32::from(h.x.abs() < 0.17 && h.z.abs() < 0.13 && h.y < 0.25);
                if let Some(l) = last {
                    let v = h - l[s];
                    fast[s] = fast[s].max(v.length());
                    turns[s] += u32::from(v.length() > 0.012 && before[s].length() > 0.012 && v.dot(before[s]) < 0.0);
                    before[s] = v;
                }
                line += &format!(
                    "| hand {:+.2} {:+.2} {:+.2} elbow {:+.2} {:+.2} {:+.2} ",
                    h.x, h.y, h.z, e.x, e.y, e.z
                );
            }
            if long {
                println!("{line}");
            }
            last = Some(hands);
        }
        println!(
            "{name:12} left: back {:+.2} behind {:2} inside {:2} turns {} fast {:.2}   right: back {:+.2} behind {:2} inside {:2} turns {} fast {:.2}",
            back[0], behind[0], inside[0], turns[0], fast[0], back[1], behind[1], inside[1], turns[1], fast[1]
        );
    }
}
