//! Watches every joint of both fighters through whole bot fights and says where one does what a joint cannot:
//! knees and elbows bent backwards, thighs too far behind, limbs twisted round their own length, and bones that
//! turn over from one tick to the next. For each action, the worst of it. `joints robot`, or any other name.
use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::data::Spot;
use dreamland_fight::skeleton::Bone::{self, *};
use dreamland_fight::{Action, Fighter, Kind, Vec3, World};
use std::collections::BTreeMap;

type Axes = [Vec3; 3];

fn axes(f: &Fighter, b: Bone) -> Axes {
    let at = |s| f.body.spot(s, f.pos, false).0;
    let c = at(Spot::On(b));
    [Vec3::X, Vec3::Y, Vec3::Z].map(|a| (at(Spot::Near(b, a * 0.1)) - c).normalize_or(a))
}

/// `v` as `a` sees it: right, up, ahead.
fn seen(a: &Axes, v: Vec3) -> Vec3 {
    Vec3::new(v.dot(a[0]), v.dot(a[1]), v.dot(a[2]))
}

/// How far `b` is turned against `a`, in degrees.
fn between(a: &Axes, b: &Axes) -> f32 {
    let trace: f32 = (0..3).map(|i| a[i].dot(b[i])).sum();
    ((trace - 1.0) * 0.5).clamp(-1.0, 1.0).acos().to_degrees()
}

#[derive(Default, Clone)]
struct Worst {
    ticks: u32,
    /// (ticks, worst, frame it was worst on)
    marks: [(u32, f32, u16); 8],
}

const NAMES: [&str; 8] = [
    "knee back",
    "knee aside",
    "thigh behind",
    "thigh twist",
    "elbow back",
    "arm twist",
    "leg flips",
    "arm flips",
];

fn main() {
    let who = std::env::args().nth(1).unwrap_or("third".into());
    let kind = Kind::ALL
        .into_iter()
        .find(|k| format!("{k:?}").eq_ignore_ascii_case(&who))
        .expect("a fighter");
    let long = std::env::args().nth(2).is_some();
    let mut all: BTreeMap<String, Worst> = BTreeMap::new();
    for seed in 0..40u32 {
        let mut w = World::new([kind, Kind::ALL[seed as usize % Kind::ALL.len()]]);
        let mut bots = [0, 1].map(|i| Bot::new(Level::Hard, seed * 4 + i));
        let mut last: Option<Vec<Axes>> = None;
        for _ in 0..3600 {
            let inputs = [0, 1].map(|i| bots[i].act(&w, i));
            w.step(inputs);
            let f = &w.fighters[0];
            if matches!(f.action, Action::Out) {
                last = None;
                continue;
            }
            let name = match f.action {
                Action::Attack { m, .. } => format!("{m:?}"),
                a => format!("{a:?}").split([' ', '{']).next().unwrap().to_lowercase(),
            };
            let e = all.entry(name).or_default();
            e.ticks += 1;
            let mut mark = |i: usize, bad: f32, most: f32| {
                if bad > most {
                    let m = &mut e.marks[i];
                    m.0 += 1;
                    if bad > m.1 {
                        (m.1, m.2) = (bad, f.frame);
                    }
                }
            };
            let at = |b| f.body.spot(Spot::On(b), f.pos, false).0;
            let hips = axes(f, Pelvis);
            let chest = axes(
                f,
                if f.kind == Kind::Third || f.kind == Kind::Ball {
                    Spine3
                } else {
                    Pelvis
                },
            );
            let mut now = vec![];
            for (thigh, calf, foot) in [(ThighL, CalfL, FootL), (ThighR, CalfR, FootR)] {
                let (a, b) = ((at(calf) - at(thigh)).normalize(), (at(foot) - at(calf)).normalize());
                let t = axes(f, thigh);
                // Which way the lower leg goes off the line of the upper, seen from the thigh itself: only back.
                let off = seen(&t, b - a * a.dot(b));
                mark(0, off.z.asin().to_degrees(), 6.0);
                mark(1, off.x.abs().min(1.0).asin().to_degrees(), 14.0);
                let h = seen(&hips, a);
                mark(2, (-h.z).atan2(-h.y).to_degrees() * f32::from(h.y < 0.2), 50.0);
                // Where the front of the thigh should be: ahead when it hangs, up when it is raised.
                let front = Vec3::new(0.0, h.z, -h.y).normalize_or(Vec3::Z);
                let is = seen(&hips, t[2]);
                mark(3, front.dot(is).clamp(-1.0, 1.0).acos().to_degrees(), 50.0);
                now.extend([t, axes(f, calf)].map(|a| a.map(|v| seen(&hips, v))));
            }
            if kind == Kind::Third || kind == Kind::Ball {
                for (upper, lower, hand) in [(UpperArmL, LowerArmL, HandL), (UpperArmR, LowerArmR, HandR)] {
                    let (a, b) = ((at(lower) - at(upper)).normalize(), (at(hand) - at(lower)).normalize());
                    let u = axes(f, upper);
                    let off = seen(&u, b - a * a.dot(b));
                    // The fold of an elbow is in front of it.
                    mark(4, (-off.z).asin().to_degrees(), 20.0);
                    mark(
                        5,
                        between(&u, &axes(f, lower)) - a.dot(b).clamp(-1.0, 1.0).acos().to_degrees(),
                        25.0,
                    );
                    now.extend([u, axes(f, lower)].map(|a| a.map(|v| seen(&chest, v))));
                }
            }
            if let Some(l) = last.replace(now.clone()).filter(|_| f.body.spin.1 == Vec3::ZERO) {
                for (i, (a, b)) in l.iter().zip(&now).enumerate() {
                    mark(if i < 4 { 6 } else { 7 }, between(a, b), 75.0);
                    if long && i >= 4 && between(a, b) > 75.0 {
                        let (u, h) = [(UpperArmL, HandL), (UpperArmR, HandR)][(i - 4) / 2];
                        println!(
                            "# {:?} {} bone {} {:.0}° hand {:.2}",
                            f.action,
                            f.frame,
                            i - 4,
                            between(a, b),
                            seen(&chest, at(h) - at(u))
                        );
                    }
                }
            }
        }
    }
    for (name, w) in all {
        let bad: Vec<_> = (0..8)
            .filter(|i| w.marks[*i].0 > 0)
            .map(|i| format!("{} {}x {:.0}° fr {}", NAMES[i], w.marks[i].0, w.marks[i].1, w.marks[i].2))
            .collect();
        println!("{name:14} {:6} ticks  {}", w.ticks, bad.join(" | "));
    }
}
