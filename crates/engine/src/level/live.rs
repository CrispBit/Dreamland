//! A level while somebody is in it: doors that open, items that are taken, zones that notice you.

use super::part::{Door, Exit, Item, Reset, Ring, Zone};
use super::{Level, Spot};
use bevy::math::Vec3;

/// Something the story or the game may care about.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// From a zone or an item.
    Event(String),
    /// An item was picked up. Its event comes right after.
    Taken(String),
    Opened(String),
    Exit(Exit),
    /// Back to a spot.
    Reset(String),
    /// Walked into a ring, by its place in `things`.
    Ring(usize),
}

#[derive(Clone, Copy, Default, Debug)]
struct State {
    /// How far open, 0 to 1, or how long ago it was taken.
    open: f32,
    moving: bool,
    /// Someone was in it last time.
    inside: bool,
    /// Has done what it does.
    spent: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Live {
    pub level: Level,
    state: Vec<State>,
    /// Told from outside since the last step.
    told: Vec<String>,
    /// Where the level has been moved to, see [`Live::centre`].
    pub offset: Vec3,
}

const DT: f32 = 1.0 / 60.0;
/// A door with nobody to wait for opens for you from here.
const NEAR: f32 = 1.6;

impl Live {
    pub fn new(level: Level) -> Self {
        Self {
            state: vec![default(); level.things.len()],
            level,
            told: vec![],
            offset: Vec3::ZERO,
        }
    }

    /// The same as if a zone had said it.
    pub fn tell(&mut self, event: &str) {
        self.told.push(event.into());
    }

    /// How far open a door is, 0 to 1.
    pub fn open(&self, thing: usize) -> f32 {
        self.state.get(thing).map_or(0.0, |s| s.open)
    }

    pub fn taken(&self, thing: usize) -> bool {
        self.state.get(thing).is_some_and(|s| s.spent)
    }

    /// Shut a door again, whatever opened it.
    pub fn shut(&mut self, event: &str) {
        for (i, t) in self.level.things.iter().enumerate() {
            if t.part::<Door>().is_some_and(|d| d.opens_on == event) {
                self.state[i] = default();
                self.level
                    .solids
                    .iter_mut()
                    .filter(|s| s.door == Some(i))
                    .for_each(|s| s.gone = false);
            }
        }
    }

    /// Move the level so that a point of it is in the middle of the world. Returns how far it went.
    pub fn centre(&mut self, on: Vec3) -> Vec3 {
        self.level.shift(-on);
        self.offset -= on;
        -on
    }

    /// Where to stand after a fall.
    pub fn spot(&self, name: &str) -> Spot {
        let spots = &self.level.spots;
        let some = spots.get(name).or(spots.get("start")).or(spots.values().next());
        some.copied().unwrap_or(Spot {
            pos: Vec3::ZERO,
            facing: bevy::math::Vec2::NEG_Y,
        })
    }

    /// A ring has been won: nobody waits there any more.
    pub fn won(&mut self, ring: usize) {
        self.state[ring].spent = true;
    }

    /// One tick with someone's feet at `feet`.
    pub fn step(&mut self, feet: Vec3) -> Vec<News> {
        let mut news = vec![];
        let body = feet + Vec3::Y * 0.9;
        for (i, (t, s)) in self.level.things.iter().zip(&mut self.state).enumerate() {
            let ring = t.part::<Ring>();
            let inside = match &ring {
                // A ring is a floor, not a volume: you are in it when you are on it.
                Some(r) => {
                    let d = feet - t.pos;
                    d.y.abs() < 1.0 && d.with_y(0.0).length() < r.radius * 0.55
                }
                None => t.holds(feet + Vec3::Y * 0.1) || t.holds(body),
            };
            let entered = !std::mem::replace(&mut s.inside, inside) && inside;
            if let Some(z) = t.part::<Zone>().filter(|z| entered && !(z.once && s.spent)) {
                s.spent = true;
                news.push(News::Event(z.event));
            }
            if entered && ring.is_some() && !s.spent {
                news.push(News::Ring(i));
            }
            if entered && let Some(e) = t.part::<Exit>() {
                news.push(News::Exit(e));
            }
            if entered && let Some(r) = t.part::<Reset>() {
                news.push(News::Reset(r.spot));
            }
            if let Some(i) = t.part::<Item>().filter(|_| !s.spent)
                && (t.pos - body).length() < 1.1
            {
                s.spent = true;
                news.push(News::Taken(t.name.clone()));
                news.push(News::Event(i.event));
            }
        }
        if feet.y < self.level.air.bottom {
            news.push(News::Reset("start".into()));
        }
        let heard: Vec<String> = std::mem::take(&mut self.told);
        let said = |e: &String| heard.contains(e) || news.iter().any(|n| matches!(n, News::Event(x) if x == e));
        let mut opened = vec![];
        for (i, t) in self.level.things.iter().enumerate() {
            let Some(d) = t.part::<Door>() else { continue };
            let s = &mut self.state[i];
            let near = (t.pos - feet).with_y(0.0).length() < NEAR && (t.pos.y - feet.y).abs() < 2.5;
            if !s.moving && (if d.opens_on.is_empty() { near } else { said(&d.opens_on) }) {
                s.moving = true;
                opened.push(News::Opened(t.name.clone()));
            }
            if s.moving && s.open < 1.0 {
                s.open = (s.open + DT / d.seconds.max(DT)).min(1.0);
            }
            if s.open >= 0.5 {
                self.level
                    .solids
                    .iter_mut()
                    .filter(|s| s.door == Some(i))
                    .for_each(|s| s.gone = true);
            }
        }
        news.extend(opened);
        news
    }
}

fn default<T: Default>() -> T {
    T::default()
}
