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
            Stuff::Knit => (0.045, 0.90),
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
            Stuff::Knit => 1.15,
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
    pos: Vec3,
    old: Vec3,
    /// How close to each thigh's middle it may come.
    clear: [f32; 2],
    /// Which side of each thigh it belongs on, as the model was made.
    side: [Vec3; 2],
    /// Its neighbour round the hem, and how far away that is.
    next: Option<(usize, f32)>,
}

pub struct Soft {
    beads: Vec<Bead>,
    /// Hip and knee, left and right.
    legs: Option<[[usize; 2]; 2]>,
    owned: Vec<bool>,
    /// Where the body was, and for each bead the bone its chain grows from.
    was: Option<(Transform, Vec<Transform>)>,
    left: f32,
}

/// Distance from the middle of a thigh, and the way out.
fn off(p: Vec3, [a, b]: [Vec3; 2]) -> (Vec3, f32) {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - a - d * t, t)
}

/// A thigh in its trousers is this thick at the hip and at the knee.
fn thick(t: f32) -> f32 {
    0.108 - 0.028 * t
}

impl Soft {
    pub fn new(names: &[String], plan: &[Rest]) -> Self {
        let bone = |n: String| names.iter().position(|x| *x == n);
        let role = |r: Role| plan.iter().position(|b| b.role == r);
        let leg = |s| Some([role(Role::Thigh(s))?, role(Role::Calf(s))?]);
        let legs = leg(0).zip(leg(1)).map(|(a, b)| [a, b]);
        let mut beads: Vec<Bead> = vec![];
        for (kind, stuff) in [("skirt", Stuff::Knit), ("hair", Stuff::Hair)] {
            let mut rings: Vec<Vec<usize>> = vec![];
            for i in 0.. {
                let Some(root) = bone(format!("{kind}_{i}_1")) else { break };
                let mut chain = vec![];
                for j in 2.. {
                    let Some(b) = bone(format!("{kind}_{i}_{j}")) else { break };
                    let rest = plan[b].pos;
                    let clear = legs.map_or([0.0; 2], |l| {
                        l.map(|l| {
                            let (d, t) = off(rest, l.map(|b| plan[b].pos));
                            // Never more than it already is when standing.
                            d.length().min(thick(t))
                        })
                    });
                    let side = legs.map_or([Vec3::Z; 2], |l| {
                        l.map(|l| off(rest, l.map(|b| plan[b].pos)).0.normalize_or(Vec3::Z))
                    });
                    chain.push(beads.len());
                    beads.push(Bead {
                        bone: b,
                        from: chain.len().checked_sub(2).map(|k| chain[k]),
                        root,
                        stuff,
                        len: rest.distance(plan[plan[b].parent.unwrap_or(root)].pos),
                        pos: rest,
                        old: rest,
                        clear,
                        side,
                        next: None,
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
        let mut owned = vec![false; plan.len()];
        for b in &beads {
            owned[b.bone] = true;
            owned[b.root] = true;
        }
        Self {
            beads,
            legs,
            owned,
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
        let legs = self.legs.map(|l| l.map(|l| l.map(|b| *whole * posed[b].pos)));
        while self.left >= 1.0 / RATE {
            self.left -= 1.0 / RATE;
            self.once(&target, &fixed, legs, plan, posed, whole);
        }
        self.turn(plan, posed, whole);
    }

    fn once(&mut self, target: &[Vec3], fixed: &[Vec3], legs: Option<[[Vec3; 2]; 2]>, plan: &[Rest], posed: &[Posed], whole: &Transform) {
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
        for _ in 0..3 {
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
                        let thigh = self.legs.map_or(Quat::IDENTITY, |l| posed[l[s][0]].turn);
                        let b = &mut self.beads[i];
                        // What was in front of a leg ends up on top of it, however fast it rises.
                        let out = whole.rotation * thigh * b.side[s];
                        let (d, _) = off(b.pos, *leg);
                        if d.dot(out) < 0.0 && d.length() < b.clear[s] * 2.0 {
                            b.pos -= out * d.dot(out);
                        }
                        let (d, _) = off(b.pos, *leg);
                        let l = d.length();
                        if l < b.clear[s] {
                            // Straight through the middle there is no way out but forward and up.
                            let out = if l > 1e-3 {
                                d / l
                            } else {
                                whole.rotation * Vec3::new(0.0, 0.7, -0.7)
                            };
                            b.pos += out * (b.clear[s] - l);
                        }
                    }
                }
                let b = &self.beads[i];
                let from = b.from.map_or(fixed[i], |f| self.beads[f].pos);
                let (len, give) = (b.len * whole.scale.y, b.stuff.give());
                let b = &mut self.beads[i];
                b.pos = target[i] + (b.pos - target[i]).clamp_length_max(len * give);
                b.pos = from + (b.pos - from).normalize_or(Vec3::NEG_Y) * len;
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
            posed[b.bone].pos = posed[up].pos + turn * (plan[b.bone].pos - plan[up].pos) * posed[up].size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two legs and a hem of eight chains around them.
    fn doll() -> (Vec<String>, Vec<Rest>) {
        let mut names = vec!["Root".to_string()];
        let mut plan = vec![Rest::new(None, Role::Root, Vec3::ZERO)];
        for (s, x) in [(0, -0.1), (1, 0.1)] {
            names.extend(["thigh".into(), "calf".into()]);
            plan.push(Rest::new(Some(0), Role::Thigh(s), Vec3::new(x, 1.0, 0.0)));
            plan.push(Rest::new(Some(plan.len() - 1), Role::Calf(s), Vec3::new(x, 0.55, 0.0)));
        }
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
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
        let front = names.iter().position(|n| n == "skirt_3_3").unwrap();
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
        let (d, t) = off(posed[front].pos, [posed[3].pos, posed[4].pos]);
        assert!(d.length() > thick(t) - 0.02, "{}", d.length());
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
