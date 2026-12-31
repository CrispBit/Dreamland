//! Finds the mistakes that only show when somebody plays: `--check-levels`, and the Check button.

use super::part::{Door, Exit, Item, Platform, Reset, Ring, Stage, Zone};
use super::walk::{TALL, Walker};
use super::{Level, load};
use bevy::math::{Vec2, Vec3};

impl Level {
    /// A stage to fight on, rather than a place to walk about in.
    pub fn stage(&self) -> Option<(&super::Thing, Stage)> {
        self.things.iter().find_map(|t| Some((t, t.part::<Stage>()?)))
    }

    /// Everything wrong with it, in words.
    pub fn check(&self) -> Vec<String> {
        let mut out = self.problems.clone();
        let others = load::all();
        if !self.lights.iter().any(|l| l.power > 0.0) {
            out.push("there is no light in it".into());
        }
        if self.air.ray_fill != -1.0 && !(0.0..=1.0).contains(&self.air.ray_fill) {
            out.push("Ray fill must be -1 for automatic or between 0 and 1".into());
        }
        if !["", "main-menu", "fight"].contains(&self.air.music.as_str())
            && !load::assets().join(format!("music/{}.ogg", self.air.music)).exists()
        {
            out.push(format!("there is no music called {}", self.air.music));
        }
        if let Some((t, _)) = self.stage() {
            if t.pos.length() > 0.01 {
                out.push(format!(
                    "{}: the middle of a stage has to be at the middle of the level, it is at {}",
                    t.name, t.pos
                ));
            }
            return out;
        }
        if self.things.iter().any(|t| t.part::<Platform>().is_some()) {
            out.push("there are platforms but no Stage".into());
        }
        if self.solids.is_empty() && self.ground.is_empty() {
            out.push("there is nothing to stand on: no Solid and no Ground".into());
            return out;
        }
        if !self.spots.contains_key("start") {
            out.push("there is no spot called start".into());
        }
        for (name, s) in self.spots.iter().filter(|(name, _)| self.lands(name)) {
            let mut w = Walker::new(s.pos + Vec3::Y * 0.05, Vec2::NEG_Y);
            if !w.free(self) {
                out.push(format!("{name}: there is something in the way of anyone standing here"));
                continue;
            }
            for _ in 0..90 {
                w.step(self, Vec2::ZERO, false, false);
            }
            let fell = s.pos.y - w.pos.y;
            if !w.grounded || fell > 1.0 {
                out.push(format!("{name}: you fall {fell:.1} m from here"));
            }
        }
        let mut said: Vec<String> = vec![];
        said.extend(self.things.iter().filter_map(|t| t.part::<Zone>()).map(|z| z.event));
        said.extend(self.things.iter().filter_map(|t| t.part::<Item>()).map(|i| i.event));
        for t in &self.things {
            let name = &t.name;
            if let Some(e) = t.part::<Exit>() {
                if !others.contains(&e.level) {
                    out.push(format!("{name}: leads to a level called \"{}\", which is not there", e.level));
                } else if e.level != self.name
                    && let Ok(there) = Level::read(&e.level)
                    && !there.spots.contains_key(&e.spot)
                {
                    out.push(format!("{name}: {} has no spot called \"{}\"", e.level, e.spot));
                } else if e.level == self.name && !self.spots.contains_key(&e.spot) {
                    out.push(format!("{name}: there is no spot called \"{}\"", e.spot));
                }
            }
            if let Some(r) = t.part::<Reset>()
                && !self.spots.contains_key(&r.spot)
            {
                out.push(format!("{name}: puts you back at \"{}\", and there is no such spot", r.spot));
            }
            if t.part::<Zone>().is_some_and(|z| z.event.is_empty()) || t.part::<Item>().is_some_and(|i| i.event.is_empty()) {
                out.push(format!("{name}: it has no event, so nothing will notice"));
            }
            if let Some(r) = t.part::<Ring>() {
                self.ring(t.pos, r.radius, name, &mut out);
            }
        }
        out
    }

    /// Whether the level itself puts anybody at a spot. The rest may just mark something.
    fn lands(&self, spot: &str) -> bool {
        spot == "start"
            || self.things.iter().any(|t| {
                t.part::<Reset>().is_some_and(|r| r.spot == spot)
                    || t.part::<Exit>().is_some_and(|e| e.level == self.name && e.spot == spot)
            })
    }

    /// What may be meant: blocked spots nobody is put at, and doors that nothing in the level opens.
    pub fn notes(&self) -> Vec<String> {
        let blocked = self
            .spots
            .iter()
            .filter(|(name, s)| !self.lands(name) && !Walker::new(s.pos + Vec3::Y * 0.05, Vec2::NEG_Y).free(self));
        let blocked = blocked.map(|(name, _)| format!("{name}: nobody could stand here. Fine if it only marks something"));
        let events: Vec<String> = self
            .things
            .iter()
            .flat_map(|t| [t.part::<Zone>().map(|z| z.event), t.part::<Item>().map(|i| i.event)])
            .flatten()
            .collect();
        let doors = self.things.iter().filter_map(|t| Some((&t.name, t.part::<Door>()?)));
        let shut = doors
            .filter(|(_, d)| !d.opens_on.is_empty() && !events.contains(&d.opens_on))
            .map(|(name, d)| {
                format!(
                    "{name}: waits for \"{}\", which nothing in this level says. Fine if the story does",
                    d.opens_on
                )
            });
        blocked.chain(shut).collect()
    }

    /// Fights are on a flat floor with nothing standing in it.
    fn ring(&self, at: Vec3, radius: f32, name: &str, out: &mut Vec<String>) {
        if !(5.5..=40.0).contains(&radius) {
            out.push(format!("{name}: a ring is between 5.5 and 40 m, not {radius}"));
            return;
        }
        let (mut uneven, mut blocked) = (0.0f32, None);
        for i in 0..600 {
            let r = radius * (i as f32 / 600.0).sqrt();
            let p = at + Vec3::new((i as f32 * 2.4).cos() * r, 0.0, (i as f32 * 2.4).sin() * r);
            let top = |s: &super::Solid| match &s.shape {
                super::Shape::Box(lo, hi) => {
                    let in_it = (lo.x..=hi.x).contains(&p.x) && (lo.z..=hi.z).contains(&p.z);
                    in_it.then_some((lo.y, hi.y))
                }
                super::Shape::Hull(h) => h.span(Vec2::new(p.x, p.z)).map(|(a, b, _)| (a, b)),
            };
            let mut floor = self.floor(p + Vec3::Y * 0.3).unwrap_or(f32::MIN);
            for s in self.solid() {
                let Some((lo, hi)) = top(s) else { continue };
                if hi <= at.y + 0.3 {
                    floor = floor.max(hi);
                } else if lo < at.y + TALL && hi > at.y + 0.3 {
                    blocked = Some(s.name.clone());
                }
            }
            uneven = uneven.max((floor - at.y).abs());
        }
        if let Some(b) = blocked {
            out.push(format!("{name}: {b} stands inside the ring, and fighters would go through it"));
        }
        if uneven > 1.0 {
            out.push(format!("{name}: part of the ring has no floor under it"));
        } else if uneven > 0.06 {
            out.push(format!(
                "{name}: the ground in the ring is up to {:.0} cm off level",
                uneven * 100.0
            ));
        }
    }
}
