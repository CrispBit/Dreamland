//! A bad connection on purpose: packets come late, twice, in the wrong order, or not at all. The luck
//! is seeded.

use crate::{How, Wire};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_time::Instant;

/// One way, in milliseconds and percent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub delay: f32,
    /// Up to this much more, different for each packet, so they overtake each other.
    pub jitter: f32,
    /// Lost ones tend to come in rows.
    pub loss: f32,
    pub twice: f32,
}

impl Weather {
    /// `80,20,5`: delay, jitter, loss.
    pub fn read(s: &str) -> Option<Self> {
        let mut n = s
            .split(',')
            .map(|n| n.trim().parse::<f32>().ok().filter(|n| (0.0..=5000.0).contains(n)));
        Some(Self {
            delay: n.next()??,
            jitter: n.next().unwrap_or(Some(0.0))?,
            loss: n.next().unwrap_or(Some(0.0))?.min(100.0),
            twice: 0.0,
        })
    }
}

/// Packets on their way.
pub struct Rough {
    pub weather: Weather,
    rand: u64,
    way: Vec<(Duration, How, Vec<u8>)>,
    /// When the last thing that has to come in order arrives.
    last: Duration,
    unlucky: bool,
    pub lost: u32,
}

impl Rough {
    pub fn new(weather: Weather, seed: u64) -> Self {
        Self {
            weather,
            rand: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            way: vec![],
            last: Duration::ZERO,
            unlucky: false,
            lost: 0,
        }
    }

    /// 0 to 1.
    fn roll(&mut self) -> f32 {
        self.rand ^= self.rand << 13;
        self.rand ^= self.rand >> 7;
        self.rand ^= self.rand << 17;
        (self.rand >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn push(&mut self, now: Duration, how: How, data: Vec<u8>) {
        let w = self.weather;
        let chance = if self.unlucky {
            (w.loss * 6.0).min(w.loss.max(50.0))
        } else {
            w.loss
        };
        self.unlucky = self.roll() * 100.0 < chance;
        let mut late = w.delay + self.roll() * w.jitter;
        if how == How::Sure {
            // Sent again until it gets there, and everything after it waits.
            late += if self.unlucky { w.delay * 2.0 + 200.0 } else { 0.0 };
            self.last = self.last.max(now + Duration::from_secs_f32(late / 1000.0));
            self.way.push((self.last, how, data));
            return;
        }
        if self.unlucky {
            self.lost += 1;
            return;
        }
        if self.roll() * 100.0 < w.twice {
            let again = w.delay + self.roll() * (w.jitter + 30.0);
            self.way.push((now + Duration::from_secs_f32(again / 1000.0), how, data.clone()));
        }
        self.way.push((now + Duration::from_secs_f32(late / 1000.0), how, data));
    }

    /// The next one that has arrived.
    pub fn pop(&mut self, now: Duration) -> Option<(How, Vec<u8>)> {
        let (i, _) = self.way.iter().enumerate().filter(|(_, p)| p.0 <= now).min_by_key(|(_, p)| p.0)?;
        let (_, how, data) = self.way.remove(i);
        Some((how, data))
    }

    /// When the next one arrives.
    pub fn next(&self) -> Option<Duration> {
        self.way.iter().map(|p| p.0).min()
    }
}

struct Both {
    ways: [Rough; 2],
    cut: bool,
    heard: [Duration; 2],
}

/// One end of a connection inside one program.
#[derive(Clone)]
pub struct Pipe {
    both: Arc<Mutex<Both>>,
    side: usize,
    start: Instant,
}

/// Two ends with this weather between them.
pub fn pipe(weather: Weather, seed: u64) -> [Pipe; 2] {
    let both = Arc::new(Mutex::new(Both {
        ways: [0, 1].map(|i| Rough::new(weather, seed * 2 + i)),
        cut: false,
        heard: [Duration::ZERO; 2],
    }));
    let start = Instant::now();
    [0, 1].map(|side| Pipe {
        both: both.clone(),
        side,
        start,
    })
}

impl Pipe {
    fn open(&self) -> MutexGuard<'_, Both> {
        self.both.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Nothing gets through any more, and nobody is told.
    pub fn cut(&self) {
        self.open().cut = true;
    }

    pub fn lost(&self) -> u32 {
        self.open().ways.iter().map(|w| w.lost).sum()
    }
}

impl Wire for Pipe {
    fn send(&mut self, how: How, data: Vec<u8>) {
        let now = self.start.elapsed();
        let mut b = self.open();
        if !b.cut {
            b.ways[self.side].push(now, how, data);
        }
    }

    fn receive(&mut self) -> Option<(How, Vec<u8>)> {
        let now = self.start.elapsed();
        let mut b = self.open();
        let got = if b.cut { None } else { b.ways[1 - self.side].pop(now) };
        if got.is_some() {
            b.heard[self.side] = now;
        }
        got
    }

    fn closed(&self) -> bool {
        false
    }

    fn quiet(&self) -> Duration {
        self.start.elapsed().saturating_sub(self.open().heard[self.side])
    }

    fn asleep(&self) -> bool {
        false
    }
}
