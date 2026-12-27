//! What the third's feet do on each frame of each attack on the ground, to find what looks wrong:
//! sliding, sinking in, ankles bent too far, and knees that turn away from the toes.
use dreamland_fight::skeleton::Bone;
use dreamland_fight::{Action, Input, Kind, Move, Vec3, World, data::Spot};

fn main() {
    use Move::*;
    let long = std::env::args().nth(1).is_some();
    for m in [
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
    ] {
        let mut w = World::new([Kind::Third, Kind::Third]);
        w.fighters[1].pos = Vec3::new(0.0, 0.0, 900.0);
        let still = Input::default();
        for _ in 0..220 {
            w.step([still; 2]);
        }
        let action = Action::Attack { m, air: false };
        w.fighters[0].action = action;
        w.fighters[0].frame = 0;
        w.fighters[0].hit_groups = 0;
        let mut last: Option<[[Vec3; 4]; 2]> = None;
        let (mut slide, mut sunk, mut bent, mut twist, mut jump) = ([0.0f32; 2], 0.0f32, (9.0f32, -9.0f32), 0.0f32, 0.0f32);
        for i in 0..70 {
            w.step([still; 2]);
            let f = &w.fighters[0];
            let dir = Vec3::new(f.facing.x, 0.0, f.facing.y);
            let at = |s: Spot| f.body.spot(s, f.pos, false).0;
            let now = [(Bone::ThighL, Bone::CalfL, Bone::FootL), (Bone::ThighR, Bone::CalfR, Bone::FootR)].map(|(t, c, a)| {
                [
                    at(Spot::On(t)),
                    at(Spot::On(c)),
                    at(Spot::On(a)),
                    at(Spot::Near(a, Vec3::new(0.0, -0.078, 0.138))),
                ]
            });
            let mut line = format!("{m:?} {i:2} {:?} ", f.frame);
            for s in 0..2 {
                let [hip, knee, ankle, ball] = now[s];
                let shin = (ankle - knee).normalize();
                let toe = (ball - ankle).normalize();
                // 1.0 is a right angle between the shin and the way from ankle to ball, less the slope of that.
                let ankle_bend = shin.dot(toe).clamp(-1.0, 1.0).acos().to_degrees();
                let out = (knee - (hip + ankle) * 0.5).with_y(0.0);
                let toes = (ball - ankle).with_y(0.0);
                let tw = if out.length() > 0.06 {
                    out.angle_between(toes).to_degrees()
                } else {
                    0.0
                };
                let low = ball.y < 0.05;
                let mut by = 0.0;
                if let Some(l) = last {
                    by = (ball - l[s][3]).with_y(0.0).length();
                    if low && l[s][3].y < 0.05 {
                        slide[s] += by;
                    }
                    jump = jump.max((ankle - l[s][2]).length());
                }
                sunk = sunk.min(ball.y);
                bent = (bent.0.min(ankle_bend), bent.1.max(ankle_bend));
                twist = twist.max(tw);
                line += &format!(
                    "| ankle {:+.2} {:.2} ball {:+.2} {:.2} by {by:.3} bend {ankle_bend:3.0} twist {tw:3.0} ",
                    (ankle - f.pos).dot(dir),
                    ankle.y,
                    (ball - f.pos).dot(dir),
                    ball.y
                );
            }
            if long {
                println!("{line}");
            }
            last = Some(now);
        }
        println!(
            "{m:?}: slid {:.2} {:.2} m, lowest {sunk:.3}, ankle {:.0}..{:.0}, twist {twist:.0}, fastest {jump:.2}",
            slide[0], slide[1], bent.0, bent.1
        );
    }
}
