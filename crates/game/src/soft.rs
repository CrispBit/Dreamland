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
    /// It hangs on a body, so it can be lifted off that but not pressed into it.
    fn stay_out(&mut self, hangs: Vec3, turn: Quat) {
        if self.stuff == Stuff::Knit {
            let out = turn * self.out;
            let deep = (hangs - self.pos).dot(out) - 0.02;
            self.pos += out * deep.max(0.0);
        }
    }
}

pub struct Soft {
    beads: Vec<Bead>,
    /// Hip and knee, left and right.
    legs: Option<[[usize; 2]; 2]>,
    owned: Vec<bool>,
    /// Which way each leg is away from the other.
    out: [f32; 2],
    /// Where the body was, and for each bead the bone its chain grows from.
    was: Option<(Transform, Vec<Transform>)>,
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
        way * (self.thick(way, t) * fit - l).max(0.0)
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
        for b in &beads {
            owned[b.bone] = true;
            owned[b.root] = true;
        }
        Self {
            beads,
            legs,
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
        let target: Vec<Vec3> = self.beads.iter().map(|b| *whole * posed[b.bone].pos).collect();
        let fixed: Vec<Vec3> = self.beads.iter().map(|b| *whole * posed[b.root].pos).collect();
        let holds: Vec<Transform> = self
            .beads
            .iter()
            .map(|b| {
                let up = posed[plan[b.root].parent.unwrap_or(b.root)];
                *whole * Transform::from_translation(up.pos).with_rotation(up.turn)
            })
            .collect();
        let was = self.was.replace((*whole, holds.clone()));
        let Some((_, was)) = was.filter(|w| w.0.translation.distance(whole.translation) < 1.5) else {
            for (b, t) in self.beads.iter_mut().zip(&target) {
                (b.pos, b.old) = (*t, *t);
            }
            return;
        };
        // They are carried along by the body, all but a little. Otherwise a dash, at Melee's speeds,
        // would leave them standing in the air. It is the hips or the head that carry them: those drop in a
        // crouch while the body as a whole goes nowhere.
        for ((b, now), was) in self.beads.iter_mut().zip(&holds).zip(&was) {
            let back = was.compute_affine().inverse();
            let carry = |p: Vec3| *now * back.transform_point3(p);
            let lag = if dt > 0.0 { b.stuff.lag() } else { 0.0 };
            let (p, o) = (carry(b.pos), carry(b.old));
            let left = (b.pos - p) * lag;
            (b.pos, b.old) = (p + left, o + left);
        }
        self.left = (self.left + dt).min(0.1);
        let legs = self.legs.map(|l| {
            [0, 1].map(|s| Leg {
                hip: *whole * posed[l[s][0]].pos,
                knee: *whole * posed[l[s][1]].pos,
                turn: whole.rotation * posed[l[s][0]].turn,
                out: self.out[s],
            })
        });
        while self.left >= 1.0 / RATE {
            self.left -= 1.0 / RATE;
            self.once(&target, &fixed, legs, plan, posed, whole);
        }
        self.turn(plan, posed, whole);
    }

    fn once(&mut self, target: &[Vec3], fixed: &[Vec3], legs: Option<[Leg; 2]>, plan: &[Rest], posed: &[Posed], whole: &Transform) {
        let turns: Vec<Quat> = self
            .beads
            .iter()
            .map(|b| whole.rotation * plan[b.root].parent.map_or(Quat::IDENTITY, |p| posed[p].turn))
            .collect();
        for (b, target) in self.beads.iter_mut().zip(target) {
            let (back, keep) = b.stuff.feel();
            // Its shape already allows for hanging straight down, so weight only counts when tilted.
            let up = plan[b.root].parent.map_or(Quat::IDENTITY, |p| posed[p].turn);
            let weight = Vec3::NEG_Y - whole.rotation * up * Vec3::NEG_Y;
            let speed = (b.pos - b.old) * keep;
            b.old = b.pos;
            b.pos += speed + weight * (9.8 / (RATE * RATE));
            b.pos += (*target - b.pos) * back;
        }
        for _ in 0..5 {
            for i in 0..self.beads.len() {
                // The hem stays one piece.
                if let Some((j, len)) = self.beads[i].next {
                    let d = self.beads[j].pos - self.beads[i].pos;
                    let l = d.length().max(1e-5);
                    let fix = d * ((l - l.clamp(len * 0.75, len * 1.18)) / l * 0.5);
                    self.beads[i].pos += fix;
                    self.beads[j].pos -= fix;
                }
                if let Some(legs) = legs.filter(|_| self.beads[i].stuff == Stuff::Knit) {
                    for (s, leg) in legs.iter().enumerate() {
                        let b = &mut self.beads[i];
                        // What was in front of a leg ends up on top of it, however fast it rises.
                        let out = leg.turn * b.side[s];
                        let (d, t) = leg.off(b.pos);
                        if d.dot(out) < 0.0 && d.length() < leg.thick(out, t) * 2.0 {
                            b.pos -= out * d.dot(out);
                        }
                        b.pos += leg.push(b.pos, b.fit[s]);
                        // Nor may the knit cut through it between two of them.
                        let (half, others) = (b.half, [b.next.map(|n| n.0), b.from]);
                        for (j, fit) in others.into_iter().zip(half).filter_map(|(j, h)| Some((j?, h[s]))) {
                            let mid = (self.beads[i].pos + self.beads[j].pos) * 0.5;
                            let push = leg.push(mid, fit);
                            self.beads[i].pos += push;
                            self.beads[j].pos += push;
                        }
                    }
                }
                self.beads[i].stay_out(target[i], turns[i]);
                let b = &self.beads[i];
                let from = b.from.map_or(fixed[i], |f| self.beads[f].pos);
                let (len, give) = (b.len * whole.scale.y, b.stuff.give());
                let b = &mut self.beads[i];
                b.pos = target[i] + (b.pos - target[i]).clamp_length_max(b.down * whole.scale.y * give);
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
        // Whatever else pulls at it, it never ends up inside.
        if let Some(legs) = legs {
            for (i, b) in self.beads.iter_mut().enumerate().filter(|(_, b)| b.stuff == Stuff::Knit) {
                for _ in 0..3 {
                    for (s, leg) in legs.iter().enumerate() {
                        b.pos += leg.push(b.pos, b.fit[s]);
                    }
                    b.stay_out(target[i], turns[i]);
                }
            }
        }
    }

    /// Point each bone at the bead that hangs from it.
    fn turn(&self, plan: &[Rest], posed: &mut [Posed], whole: &Transform) {
        let back = whole.compute_affine().inverse();
        for b in &self.beads {
            let up = plan[b.bone].parent.unwrap_or(b.root);
            let to = back.transform_point3(b.pos) - posed[up].pos;
            let stiff = posed[up].turn * (plan[b.bone].pos - plan[up].pos);
            let turn = Quat::from_rotation_arc(stiff.normalize_or(Vec3::Y), to.normalize_or(Vec3::Y)) * posed[up].turn;
            posed[up].turn = turn;
            posed[b.bone].turn = turn;
            posed[b.bone].pos = to + posed[up].pos;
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
        };
        assert!(
            leg.push(posed[front].pos, 0.9).length() < 0.02,
            "{}",
            leg.push(posed[front].pos, 0.9)
        );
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
