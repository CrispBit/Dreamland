//! Puts the real models through real fights and measures whether what is under the sweater comes through it.

use crate::rig::role;
use crate::soft::Soft;
use bevy::prelude::*;
use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::skeleton::{Posed, Rest, Role, link, solve};
use dreamland_fight::{Action, Kind, World};
use std::collections::BTreeMap;

/// How the sweater sits at one moment: the share of the legs under it that has come through, that lies bare, and of its
/// threads that are pulled or crushed to something no knit does. `worst` is how far the furthest point is through.
#[derive(Default)]
struct Look {
    through: f32,
    bare: f32,
    torn: f32,
    worst: f32,
}

impl Look {
    fn add(&mut self, o: &Look) {
        self.through += o.through;
        self.bare += o.bare;
        self.torn += o.torn;
        self.worst = self.worst.max(o.worst);
    }
}

struct Doll {
    low: f32,
    names: Vec<String>,
    plan: Vec<Rest>,
    hips: Vec3,
    /// Every point of the clothes: where, which way out, and its bones.
    at: Vec<Vec3>,
    out: Vec<Vec3>,
    bones: Vec<[(usize, f32); 4]>,
    /// Faces of the loose part of the sweater, and the points of the legs it has to cover.
    knit: Vec<[usize; 3]>,
    legs: Vec<usize>,
}

fn load(file: &str) -> Doll {
    let path = format!("{}/../../assets/models/{file}.glb", env!("CARGO_MANIFEST_DIR"));
    let g = gltf::Gltf::open(path).unwrap();
    let blob = g.blob.as_deref().unwrap();
    let (mut names, mut plan, mut index) = (vec![], vec![], BTreeMap::new());
    let mut stack: Vec<_> = g.default_scene().unwrap().nodes().map(|n| (n, None, Transform::IDENTITY)).collect();
    while let Some((n, up, over)) = stack.pop() {
        let (t, r, s) = n.transform().decomposed();
        let here = over
            * Transform {
                translation: t.into(),
                rotation: Quat::from_array(r),
                scale: s.into(),
            };
        let name = n.name().unwrap_or_default().to_string();
        let mut me = up;
        if up.is_some() || role(&name) == Role::Root {
            me = Some(plan.len());
            index.insert(n.index(), plan.len());
            plan.push(Rest::new(up, role(&name), here.translation));
            names.push(name);
        }
        stack.extend(n.children().map(|c| (c, me, here)));
    }
    let hips = link(&mut plan);
    let joints: Vec<usize> = g.skins().next().unwrap().joints().map(|j| index[&j.index()]).collect();
    let mesh = g.nodes().find(|n| n.name() == Some("clothes")).unwrap().mesh().unwrap();
    let (mut at, mut out, mut bones, mut faces) = (vec![], vec![], vec![], vec![]);
    for p in mesh.primitives() {
        let r = p.reader(|b| (b.index() == 0).then_some(blob));
        let from = at.len();
        at.extend(r.read_positions().unwrap().map(Vec3::from));
        out.extend(r.read_normals().unwrap().map(Vec3::from));
        let weights = r.read_weights(0).unwrap().into_f32();
        bones.extend(
            r.read_joints(0)
                .unwrap()
                .into_u16()
                .zip(weights)
                .map(|(j, w)| [0, 1, 2, 3].map(|i| (joints[j[i] as usize], w[i]))),
        );
        let i: Vec<usize> = r.read_indices().unwrap().into_u32().map(|i| from + i as usize).collect();
        faces.extend(i.chunks(3).map(|f| [f[0], f[1], f[2]]));
    }
    let share = |i: usize, yes: &dyn Fn(usize) -> bool| -> f32 { bones[i].iter().filter(|(b, _)| yes(*b)).map(|b| b.1).sum() };
    let loose = |b: usize| names[b].starts_with("skirt");
    let low = (0..at.len())
        .filter(|&i| share(i, &loose) > 0.5)
        .map(|i| at[i].y)
        .fold(9.0, f32::min);
    let leg = |b: usize| names[b] == "pelvis" || names[b].starts_with("fold_") || matches!(plan[b].role, Role::Thigh(_) | Role::Calf(_));
    let mut knit: Vec<_> = faces.into_iter().filter(|f| f.iter().any(|&i| share(i, &loose) > 0.003)).collect();
    knit.sort_unstable_by_key(|f| {
        let p = at[f[0]];
        ((p.z.atan2(p.x) * 4.0).round() as i32, (p.y * 1000.0) as i32)
    });
    let legs = (0..at.len())
        .filter(|&i| share(i, &loose) < 0.003 && share(i, &leg) > 0.9 && at[i].y < low + 0.15 && at[i].y > low - 0.15)
        .collect();
    Doll {
        low,
        names,
        plan,
        hips,
        at,
        out,
        bones,
        knit,
        legs,
    }
}

impl Doll {
    fn look(&self, posed: &[Posed]) -> Look {
        let put = |i: usize| -> (Vec3, Vec3) {
            let (mut p, mut n) = (Vec3::ZERO, Vec3::ZERO);
            for (b, w) in self.bones[i] {
                p += (posed[b].pos + posed[b].turn * ((self.at[i] - self.plan[b].pos) * posed[b].size)) * w;
                n += posed[b].turn * self.out[i] * w;
            }
            (p, n.normalize_or(Vec3::Y))
        };
        let (mut bad, mut threads) = (0, 0);
        let knit: Vec<_> = self
            .knit
            .iter()
            .map(|f| {
                let c = f.map(|i| put(i).0);
                for k in 0..3 {
                    let j = (k + 1) % 3;
                    let was = self.at[f[k]].distance(self.at[f[j]]);
                    if was >= 0.004 {
                        let ratio = c[k].distance(c[j]) / was;
                        threads += 1;
                        bad += !(0.45..1.7).contains(&ratio) as i32;
                    }
                }
                let face = (c[1] - c[0]).cross(c[2] - c[0]);
                (c, face, 0.3 * face.length())
            })
            .collect();
        let patches: Vec<_> = knit
            .chunks(16)
            .map(|faces| {
                let mut lo = Vec3::MAX;
                let mut hi = Vec3::MIN;
                for &(c, _, _) in faces {
                    for p in c {
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
                (faces, lo, hi)
            })
            .collect();
        const REACH: f32 = 0.06;
        let (mut under, mut out, mut worst, mut bare) = (0, 0, 0.0f32, 0);
        for &i in &self.legs {
            let (p, n) = put(i);
            let reach = n.abs() * REACH;
            let mut near: Option<f32> = None;
            for &(faces, lo, hi) in &patches {
                if (p + reach).cmplt(lo).any() || (p - reach).cmpgt(hi).any() {
                    continue;
                }
                for &(c, face, min) in faces {
                    let dot = face.dot(n);
                    if dot < min {
                        continue;
                    }
                    // Where the way out of the leg meets the outside of the knit.
                    let t = (c[0] - p).dot(face) / dot;
                    if t.abs() < REACH && near.is_none_or(|b| t > b) {
                        let x = p + n * t;
                        if (0..3).all(|k| (c[(k + 1) % 3] - c[k]).cross(x - c[k]).dot(face) >= 0.0) {
                            near = Some(t);
                        }
                    }
                }
            }
            match near {
                Some(t) if t < -0.002 => (out, worst) = (out + 1, worst.max(-t)),
                Some(_) => under += 1,
                None => bare += (self.at[i].y > self.low + 0.05) as i32,
            }
        }
        let all = (under + out + bare).max(1) as f32;
        Look {
            through: out as f32 / all,
            bare: bare as f32 / all,
            torn: bad as f32 / threads as f32,
            worst,
        }
    }
}

/// What each action looks like on average, and how many times it was looked at.
fn wear(d: &Doll, ticks: usize, pictures: usize) -> BTreeMap<String, (Look, f32)> {
    let mut all: BTreeMap<String, (Look, f32)> = BTreeMap::new();
    for seed in 0..2u32 {
        let mut w = World::new([Kind::Third, Kind::Third]);
        let mut bots = [0, 1].map(|i| Bot::new(Level::Hard, seed * 4 + i));
        let mut soft = Soft::new(&d.names, &d.plan);
        let mut posed = vec![Posed::REST; d.plan.len()];
        for picture in 0..ticks * pictures {
            let tick = picture / pictures;
            let sub = picture % pictures;
            if sub == 0 {
                let inputs = [0, 1].map(|i| bots[i].act(&w, i));
                w.step(inputs);
            }
            let f = &w.fighters[0];
            if matches!(f.action, Action::Out) {
                continue;
            }
            let y = &f.body;
            let k = (sub + 1) as f32 / pictures as f32;
            let (pose, extra) = y.between(f, k, Vec2::ZERO);
            solve(&d.plan, d.hips, &pose, &extra, &mut posed);
            let whole = Transform {
                translation: f.prev.lerp(f.pos, k),
                rotation: Quat::from_rotation_y(y.yaw.0 + (y.yaw.1 - y.yaw.0) * k),
                scale: y.stretch.0.lerp(y.stretch.1, k),
            };
            let dt = if f.hitlag > 0 { 0.0 } else { 1.0 / (60 * pictures) as f32 };
            soft.step(&d.plan, &mut posed, &whole, dt);
            if tick < 60 || sub != 0 {
                continue;
            }
            let name = match f.action {
                Action::Attack { m, .. } => format!("{m:?}"),
                a => format!("{a:?}").split([' ', '{', '(']).next().unwrap().to_lowercase(),
            };
            let (a, n) = all.entry(name).or_default();
            let look = d.look(&posed);
            if look.worst > a.worst {
                eprintln!(
                    "seed {seed} tick {tick} at {k}: {:?} frame {} through {:.1} mm",
                    f.action,
                    f.frame,
                    look.worst * 1000.0
                );
            }
            a.add(&look);
            *n += 1.0;
        }
    }
    all
}

#[test]
fn the_legs_stay_covered_between_ticks() {
    for (action, (look, _)) in wear(&load("third"), 1500, 2) {
        assert_eq!(look.worst, 0.0, "{action}");
    }
}

#[test]
fn the_legs_stay_covered_in_shorts() {
    let d = load("second");
    assert!(!d.legs.is_empty() && !d.knit.is_empty());
    for pictures in [1, 2] {
        for (action, (look, _)) in wear(&d, 1500, pictures) {
            assert_eq!(look.worst, 0.0, "{action}, {pictures} pictures per tick");
        }
    }
}

/// Before the cloth knew how thick his legs are, 21 % of them came through.
#[test]
fn the_legs_stay_under_the_sweater() {
    let d = load("third");
    assert!(d.legs.len() > 250 && d.knit.len() > 1000, "{} {}", d.legs.len(), d.knit.len());
    let still: Vec<Posed> = d.plan.iter().map(|b| Posed { pos: b.pos, ..Posed::REST }).collect();
    let l = d.look(&still);
    assert!(l.through == 0.0, "standing still {} up to {} m", l.through, l.worst);
    let all = wear(&d, 1500, 1);
    let (mut sum, mut n) = (Look::default(), 0.0);
    let show = |a: &Look, n: f32| {
        let part = |v: f32| v / n * 100.0;
        format!(
            "through {:4.1} %, up to {:2.0} mm  bare {:4.1} %  torn {:4.1} %",
            part(a.through),
            a.worst * 1000.0,
            part(a.bare),
            part(a.torn)
        )
    };
    for (name, (a, k)) in &all {
        println!("{name:14} {k:3}x  {}", show(a, *k));
        sum.add(a);
        n += k;
    }
    println!("{:14} {n:3}x  {}", "all", show(&sum, n));
    assert!(
        sum.through == 0.0 && sum.bare / n < 0.14 && sum.torn / n < 0.025,
        "{}",
        show(&sum, n)
    );
}
