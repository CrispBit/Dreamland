//! Loose things on a body: the hem of a sweater and hair. The models have small chains of bones for
//! them (`skirt_*` and `hair_*`, see `art/characters.py`), and here those hang, swing, and get pushed
//! aside by the legs. Only for show: the fight knows nothing of it.

use bevy::prelude::*;
use dreamland_fight::skeleton::{Posed, Rest, Role};

/// Steps a second, whatever the frame rate.
const RATE: f32 = 120.0;

#[derive(Clone, Copy, PartialEq)]
enum Stuff {
    Knit,
    Hair,
}

impl Stuff {
    /// Share of the way back to its shape each step, and of its speed it keeps.
    fn feel(self) -> (f32, f32) {
        match self {
            Stuff::Knit => (0.12, 0.90),
            Stuff::Hair => (0.030, 0.93),
        }
    }
    /// How much of the body's own movement it is left behind by.
    fn lag(self) -> f32 {
        match self {
            Stuff::Knit => 0.10,
            Stuff::Hair => 0.16,
        }
    }
    /// How far it may bend from its shape, as a share of its length.
    fn give(self) -> f32 {
        match self {
            // Up on top of a raised thigh, but never folded back on itself.
            Stuff::Knit => 1.4,
            Stuff::Hair => 0.75,
        }
    }
}

/// One joint that swings from the one before it.
struct Bead {
    bone: usize,
    /// The bead it hangs from, or the first bone of the chain.
    from: Option<usize>,
    root: usize,
    stuff: Stuff,
    len: f32,
    /// How far down its chain it is.
    down: f32,
    pos: Vec3,
    old: Vec3,
    target: Vec3,
    fixed: Vec3,
    hold: Transform,
    /// How close to each thigh it may come, as a share of how thick that is there.
    fit: [f32; 2],
    /// Which side of each thigh it belongs on, as the model was made.
    side: [Vec3; 2],
    /// Its neighbour round the hem, and how far away that is.
    next: Option<(usize, f32)>,
    /// Straight out from the body.
    out: Vec3,
    /// `fit`, half way to its neighbour and half way up to the one it hangs from.
    half: [[f32; 2]; 2],
}

impl Bead {
    fn lift(&mut self, leg: &Leg, s: usize) {
        let out = leg.turn * self.side[s];
        let (d, t) = leg.off(self.pos);
        let thick = leg.thick(out, t);
        if d.length_squared() < 4.0 * thick * thick {
            let margin = thick * leg.lift * self.fit[s] * 0.35;
            self.pos += out * (margin - d.dot(out)).max(0.0);
        }
        self.pos += leg.push(self.pos, self.fit[s]);
    }

    /// It hangs on a body, so it can be lifted off that but not pressed into it.
    fn stay_out(&mut self) {
        if self.stuff == Stuff::Knit {
            let out = self.hold.rotation * self.out;
            let deep = (self.target - self.pos).dot(out);
            self.pos += out * deep.max(0.0);
        }
    }
}

pub struct Soft {
    beads: Vec<Bead>,
    /// Hip and knee, left and right.
    legs: Option<[[usize; 2]; 2]>,
    folds: [Option<usize>; 2],
    owned: Vec<bool>,
    /// Which way each leg is away from the other.
    out: [f32; 2],
    was: Option<Vec3>,
    left: f32,
}

/// A thigh: hip, knee, and how it is turned.
#[derive(Clone, Copy)]
struct Leg {
    hip: Vec3,
    knee: Vec3,
    turn: Quat,
    /// Which way is away from the other leg.
    out: f32,
    /// A raised thigh lifts the hem relative to the pelvis, even upside down.
    lift: f32,
    fold: f32,
}

impl Leg {
    /// From the middle of it to `p`, and how far down it that is.
    fn off(&self, p: Vec3) -> (Vec3, f32) {
        let d = self.knee - self.hip;
        let t = ((p - self.hip).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
        (p - self.hip - d * t, t)
    }

    /// How thick it is that way, in its trousers and with the knit on top. Measured from the models: the bone runs
    /// well behind the middle, and near the outside.
    fn thick(&self, way: Vec3, t: f32) -> f32 {
        let way = self.turn.inverse() * way;
        let (x, z) = (way.x * self.out, way.z);
        let ahead = if z < 0.0 { 0.139 - 0.045 * t } else { 0.114 - 0.012 * t };
        let aside = if x > 0.0 { 0.076 + 0.008 * t } else { 0.116 - 0.020 * t };
        KNIT + (ahead * z * z + aside * x * x) / (x * x + z * z).max(1e-6)
    }

    /// How much of its thickness there is room for, for something that is at `p` when he stands.
    fn fit(&self, p: Vec3) -> f32 {
        let (d, t) = self.off(p);
        (d.length() / self.thick(d, t)).min(1.0)
    }

    /// What it takes to get `p` out of it.
    fn push(&self, p: Vec3, fit: f32) -> Vec3 {
        let (d, t) = self.off(p);
        let l = d.length();
        // Straight through the middle there is no way out but ahead.
        let way = if l > 1e-3 { d / l } else { self.turn * Vec3::NEG_Z };
        let front = (self.turn * Vec3::NEG_Z).dot(way).max(0.0);
        // The knit lies inside the chains at folds, most of all down the front.
        let clearance = 0.005 + t * front * (0.018 + 0.035 * self.lift - 0.12 * self.fold);
        way * ((self.thick(way, t) + clearance) * fit - l).max(0.0)
    }
}

/// How far the outside of the knit is from what it lies on.
const KNIT: f32 = 0.010;

impl Soft {
    pub fn new(names: &[String], plan: &[Rest]) -> Self {
        let bone = |n: String| names.iter().position(|x| *x == n);
        let role = |r: Role| plan.iter().position(|b| b.role == r);
        let leg = |s| Some([role(Role::Thigh(s))?, role(Role::Calf(s))?]);
        let legs = leg(0).zip(leg(1)).map(|(a, b)| [a, b]);
        let made = legs.map(|l| {
            [0, 1].map(|s| Leg {
                hip: plan[l[s][0]].pos,
                knee: plan[l[s][1]].pos,
                turn: Quat::IDENTITY,
                out: (plan[l[s][0]].pos.x - plan[l[1 - s][0]].pos.x).signum(),
                lift: 0.0,
                fold: 0.0,
            })
        });
        let mut beads: Vec<Bead> = vec![];
        for (kind, stuff) in [("skirt", Stuff::Knit), ("hair", Stuff::Hair)] {
            let mut rings: Vec<Vec<usize>> = vec![];
            for i in 0.. {
                let Some(root) = bone(format!("{kind}_{i}_1")) else { break };
                let mut chain = vec![];
                for j in 2.. {
                    let Some(b) = bone(format!("{kind}_{i}_{j}")) else { break };
                    let rest = plan[b].pos;
                    let fit = made.map_or([0.0; 2], |l| l.map(|l| l.fit(rest)));
                    let side = made.map_or([Vec3::Z; 2], |l| l.map(|l| l.off(rest).0.normalize_or(Vec3::Z)));
                    let len = rest.distance(plan[plan[b].parent.unwrap_or(root)].pos);
                    let down = len + chain.last().map_or(0.0, |&k: &usize| beads[k].down);
                    chain.push(beads.len());
                    beads.push(Bead {
                        bone: b,
                        from: chain.len().checked_sub(2).map(|k| chain[k]),
                        root,
                        stuff,
                        len,
                        down,
                        pos: rest,
                        old: rest,
                        target: rest,
                        fixed: plan[root].pos,
                        hold: Transform::IDENTITY,
                        fit,
                        side,
                        next: None,
                        out: Vec3::ZERO,
                        half: [[0.0; 2]; 2],
                    });
                }
                rings.push(chain);
            }
            if stuff == Stuff::Knit {
                for i in 0..rings.len() {
                    let other = &rings[(i + 1) % rings.len()];
                    for (&a, &b) in rings[i].iter().zip(other) {
                        beads[a].next = Some((b, plan[beads[a].bone].pos.distance(plan[beads[b].bone].pos)));
                    }
                }
            }
        }
        if let Some(made) = made {
            for i in 0..beads.len() {
                let others = [beads[i].next.map(|n| n.0), beads[i].from];
                beads[i].half = others.map(|j| made.map(|l| j.map_or(0.0, |j| l.fit((beads[i].pos + beads[j].pos) * 0.5))));
            }
        }
        let knit: Vec<usize> = (0..beads.len()).filter(|&i| beads[i].stuff == Stuff::Knit).collect();
        let middle = knit.iter().map(|&i| beads[i].pos).sum::<Vec3>() / knit.len().max(1) as f32;
        for i in knit {
            beads[i].out = ((beads[i].pos - middle) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
        }
        let mut owned = vec![false; plan.len()];
        let folds = ["fold_l", "fold_r"].map(|name| names.iter().position(|n| n == name));
        for i in folds.into_iter().flatten() {
            owned[i] = true;
        }
        for b in &beads {
            owned[b.bone] = true;
            owned[b.root] = true;
        }
        Self {
            beads,
            legs,
            folds,
            owned,
            out: made.map_or([1.0; 2], |l| l.map(|l| l.out)),
            was: None,
            left: 0.0,
        }
    }

    pub fn owns(&self, bone: usize) -> bool {
        self.owned[bone]
    }

    /// Move everything on by `dt` seconds and turn its bones. `posed` comes in as if all of it were stiff.
    pub fn step(&mut self, plan: &[Rest], posed: &mut [Posed], whole: &Transform, dt: f32) {
        if self.beads.is_empty() {
            return;
        }
        // Beads live in the world, so that turning and stopping throw them about.
        let carried = self.was.is_some_and(|p| p.distance(whole.translation) < 1.5);
        self.was = Some(whole.translation);
        // They are carried along by the body, all but a little. Otherwise a dash, at Melee's speeds,
        // would leave them standing in the air. It is the hips or the head that carry them: those drop in a
        // crouch while the body as a whole goes nowhere.
        for b in &mut self.beads {
            let up = posed[plan[b.root].parent.unwrap_or(b.root)];
            let was = b.hold;
            b.hold = *whole * Transform::from_translation(up.pos).with_rotation(up.turn);
            b.target = *whole * posed[b.bone].pos;
            if b.from.is_none() {
                b.fixed = *whole * posed[b.root].pos;
            }
            if !carried {
                (b.pos, b.old) = (b.target, b.target);
                continue;
            }
            if b.hold == was {
                continue;
            }
            let back = was.compute_affine().inverse();
            let carry = |p: Vec3| b.hold * back.transform_point3(p);
            let lag = if dt > 0.0 { b.stuff.lag() } else { 0.0 };
            let (p, o) = (carry(b.pos), carry(b.old));
            let left = (b.pos - p) * lag;
            (b.pos, b.old) = (p + left, o + left);
        }
        self.left = (self.left + dt).min(0.1);
        let legs = self.legs.map(|l| {
            let up = plan[l[0][0]].parent.map_or(Vec3::Y, |p| posed[p].turn * Vec3::Y);
            [0, 1].map(|s| {
                let thigh = posed[l[s][0]];
                let lift = up.dot(thigh.turn * Vec3::NEG_Z).max(0.0);
                // Where a thigh presses against the belly, the cloth gives on the front of the leg only.
                let mut fold = 0.0;
                if let Some(i) = self.folds[s] {
                    let high = up.dot(thigh.turn * Vec3::NEG_Y);
                    fold = ((high + 0.4) * 0.5).clamp(0.0, 0.42) * lift;
                    posed[i] = thigh;
                    if fold > 0.0 {
                        posed[i].turn *= Quat::from_rotation_x(-fold);
                    }
                }
                Leg {
                    hip: *whole * thigh.pos,
                    knee: *whole * posed[l[s][1]].pos,
                    turn: whole.rotation * thigh.turn,
                    out: self.out[s],
                    lift,
                    fold,
                }
            })
        });
        if let Some(legs) = legs {
            // Where the knit blends into the waist, a high knee can lift even its anchor.
            let back = whole.compute_affine().inverse();
            for b in self.beads.iter_mut().filter(|b| b.from.is_none() && b.stuff == Stuff::Knit) {
                let up = b.hold.rotation * Vec3::Y;
                let rise = legs
                    .iter()
                    .map(|leg| leg.push(b.target, 1.0).dot(up) * leg.lift)
                    .fold(0.0, f32::max);
                b.fixed += up * rise.min(b.len);
                posed[b.root].pos = back.transform_point3(b.fixed);
            }
        }
        let frozen = self.left < 1.0 / RATE;
        while self.left >= 1.0 / RATE {
            self.left -= 1.0 / RATE;
            self.once();
            self.fit(legs.as_ref(), whole.scale.y, false);
        }
        if let Some(legs) = legs {
            if frozen {
                // Fit this picture without advancing the simulation in hitstop or between steps.
                for b in &self.beads {
                    posed[b.bone].pos = b.pos;
                }
                self.fit(Some(&legs), whole.scale.y, true);
            }
            for b in self.beads.iter_mut().filter(|b| b.stuff == Stuff::Knit) {
                let before = b.pos;
                for _ in 0..3 {
                    for (s, leg) in legs.iter().enumerate() {
                        b.lift(leg, s);
                    }
                    b.stay_out();
                }
                if !frozen {
                    b.old += b.pos - before;
                }
            }
        }
        self.turn(plan, posed, whole, frozen && legs.is_some());
    }

    fn once(&mut self) {
        for b in &mut self.beads {
            let (back, keep) = b.stuff.feel();
            // Its shape already allows for hanging straight down, so weight only counts when tilted.
            let weight = Vec3::NEG_Y - b.hold.rotation * Vec3::NEG_Y;
            let speed = (b.pos - b.old) * keep;
            b.old = b.pos;
            b.pos += speed + weight * (9.8 / (RATE * RATE));
            b.pos += (b.target - b.pos) * back;
        }
    }

    fn lift(&mut self, i: usize, legs: &[Leg; 2]) {
        for (s, leg) in legs.iter().enumerate() {
            let b = &mut self.beads[i];
            b.lift(leg, s);
            let (half, others) = (b.half, [b.next.map(|n| n.0), b.from]);
            for (j, fit) in others.into_iter().zip(half).filter_map(|(j, h)| Some((j?, h[s]))) {
                let mid = (self.beads[i].pos + self.beads[j].pos) * 0.5;
                let push = leg.push(mid, fit);
                self.beads[i].pos += push;
                self.beads[j].pos += push;
            }
        }
    }

    fn fit(&mut self, legs: Option<&[Leg; 2]>, scale: f32, frozen: bool) {
        for _ in 0..5 {
            for i in 0..self.beads.len() {
                if frozen && self.beads[i].stuff == Stuff::Hair {
                    continue;
                }
                // The hem stays one piece.
                if let Some((j, len)) = self.beads[i].next {
                    let d = self.beads[j].pos - self.beads[i].pos;
                    let l = d.length().max(1e-5);
                    let fix = d * ((l - l.clamp(len * 0.75, len * 1.18)) / l * 0.5);
                    self.beads[i].pos += fix;
                    self.beads[j].pos -= fix;
                }
                if let Some(legs) = legs.filter(|_| self.beads[i].stuff == Stuff::Knit) {
                    self.lift(i, legs);
                }
                self.beads[i].stay_out();
                let b = &self.beads[i];
                let from = b.from.map_or(b.fixed, |f| self.beads[f].pos);
                let (len, give) = (b.len * scale, b.stuff.give());
                let b = &mut self.beads[i];
                b.pos = b.target + (b.pos - b.target).clamp_length_max(b.down * scale * give);
                // Knit stretches a little.
                let d = b.pos - from;
                let l = d.length();
                let long = if b.stuff == Stuff::Knit {
                    l.clamp(len * 0.6, len * 1.2)
                } else {
                    len
                };
                b.pos = from + d.normalize_or(Vec3::NEG_Y) * long;
            }
        }
    }

    /// Point each bone at the bead that hangs from it.
    fn turn(&mut self, plan: &[Rest], posed: &mut [Posed], whole: &Transform, frozen: bool) {
        let back = whole.compute_affine().inverse();
        for b in &mut self.beads {
            let up = plan[b.bone].parent.unwrap_or(b.root);
            let to = back.transform_point3(b.pos) - posed[up].pos;
            let stiff = posed[up].turn * (plan[b.bone].pos - plan[up].pos);
            let turn = Quat::from_rotation_arc(stiff.normalize_or(Vec3::Y), to.normalize_or(Vec3::Y)) * posed[up].turn;
            posed[up].turn = turn;
            posed[b.bone].turn = turn;
            if frozen {
                b.pos = posed[b.bone].pos;
            }
            posed[b.bone].pos = to + posed[up].pos;
            if b.stuff == Stuff::Knit {
                // A shortened link must take the knit over the knee with it, but leave the back hanging.
                let shortest = (0.8 + b.out.z * 0.4).clamp(0.7, 1.0);
                posed[up].size = (to.length() / b.len).clamp(shortest, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two legs and a hem of twelve chains around them, one of them right in front of each leg.
    fn doll() -> (Vec<String>, Vec<Rest>) {
        let mut names = vec!["Root".to_string()];
        let mut plan = vec![Rest::new(None, Role::Root, Vec3::ZERO)];
        for (s, x) in [(0, -0.1), (1, 0.1)] {
            names.extend(["thigh".into(), "calf".into()]);
            plan.push(Rest::new(Some(0), Role::Thigh(s), Vec3::new(x, 1.0, 0.0)));
            plan.push(Rest::new(Some(plan.len() - 1), Role::Calf(s), Vec3::new(x, 0.55, 0.0)));
        }
        for i in 0..12 {
            let a = i as f32 * std::f32::consts::TAU / 12.0;
            let out = Vec3::new(a.sin() * 0.2, 0.0, a.cos() * 0.17);
            for (j, y) in [(1, 1.08), (2, 0.98), (3, 0.89)] {
                names.push(format!("skirt_{i}_{j}"));
                let parent = if j == 1 { 0 } else { plan.len() - 1 };
                plan.push(Rest::new(Some(parent), Role::Follow, out + Vec3::Y * y));
            }
        }
        (names, plan)
    }

    fn stiff(plan: &[Rest]) -> Vec<Posed> {
        plan.iter().map(|b| Posed { pos: b.pos, ..Posed::REST }).collect()
    }

    #[test]
    fn a_hem_hangs_still_until_a_knee_lifts_it() {
        let (names, plan) = doll();
        let mut soft = Soft::new(&names, &plan);
        let front = names.iter().position(|n| n == "skirt_5_3").unwrap();
        let mut posed = stiff(&plan);
        for _ in 0..60 {
            posed = stiff(&plan);
            soft.step(&plan, &mut posed, &Transform::IDENTITY, 1.0 / 60.0);
        }
        assert!(posed[front].pos.distance(plan[front].pos) < 0.01);
        // The right knee comes up in front (-Z).
        for _ in 0..60 {
            posed = stiff(&plan);
            posed[4].pos = Vec3::new(0.1, 1.02, -0.45);
            posed[3].turn = Quat::from_rotation_x(1.6);
            soft.step(&plan, &mut posed, &Transform::IDENTITY, 1.0 / 60.0);
        }
        assert!(posed[front].pos.y > plan[front].pos.y + 0.05, "{}", posed[front].pos);
        let leg = Leg {
            hip: posed[3].pos,
            knee: posed[4].pos,
            turn: posed[3].turn,
            out: 1.0,
            lift: 1.0,
            fold: 0.0,
        };
        assert!(
            leg.push(posed[front].pos, 0.9).length() < 0.02,
            "{}",
            leg.push(posed[front].pos, 0.9)
        );
    }

    #[test]
    fn a_knee_lifts_the_hem_even_during_hitstop() {
        let (names, plan) = doll();
        let mut soft = Soft::new(&names, &plan);
        soft.step(&plan, &mut stiff(&plan), &Transform::IDENTITY, 1.0 / 60.0);
        let mut posed = stiff(&plan);
        posed[4].pos = Vec3::new(0.1, 1.02, -0.45);
        posed[3].turn = Quat::from_rotation_x(1.6);
        let mut again = posed.clone();
        soft.step(&plan, &mut posed, &Transform::IDENTITY, 0.0);
        soft.step(&plan, &mut again, &Transform::IDENTITY, 0.0);
        let front = names.iter().position(|n| n == "skirt_5_3").unwrap();
        assert!(posed[front].pos.y > 1.0, "{}", posed[front].pos);
        for (a, b) in posed.iter().zip(again) {
            assert!(a.pos.distance(b.pos) < 1e-5, "drift in hitstop: {} to {}", a.pos, b.pos);
        }
    }

    #[test]
    fn a_dash_does_not_tear_it_off() {
        let (names, plan) = doll();
        let mut soft = Soft::new(&names, &plan);
        for i in 0..90 {
            let mut posed = stiff(&plan);
            let whole = Transform::from_xyz(0.0, 0.0, -0.23 * i.min(60) as f32);
            soft.step(&plan, &mut posed, &whole, 1.0 / 60.0);
            for (p, r) in posed.iter().zip(&plan) {
                assert!(p.pos.is_finite() && p.pos.distance(r.pos) < 0.2);
            }
        }
    }
}
