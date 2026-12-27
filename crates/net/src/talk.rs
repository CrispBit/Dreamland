//! What two connected players say to each other, from hello to bye.

use crate::round::{Round, Tick};
use crate::{How, VERSION, Wire};
use dreamland_fight::replay::RULES;
use dreamland_fight::sum::checksum;
use dreamland_fight::{Arena, Input, Kind};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use std::time::Duration;

/// Quiet for this long is lost.
const LOST: Duration = Duration::from_secs(12);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
enum Word {
    /// Whoever invited chooses the stage. The number counts up with every choice.
    Stage {
        n: u32,
        name: String,
    },
    /// Has loaded that stage, and this is what its rules add up to. Nothing if it cannot.
    Loaded {
        n: u32,
        sum: Option<u64>,
    },
    /// Wants to begin this round, as this fighter.
    Ready {
        round: u8,
        kind: u8,
    },
    /// The one with the higher number counts, whoever said it.
    Pause {
        n: u32,
        on: bool,
    },
    /// The two games have come apart at this frame.
    Apart {
        frame: u32,
    },
    Bye,
}

/// The same bytes in every version, so that even a stranger can be told apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hello {
    pub version: u8,
    pub rules: u32,
    /// How a short fight comes out here, and how long the count before it is. It differs if anything about
    /// the fight does.
    pub probe: u64,
}

const HELLO: &[u8; 4] = b"DLhi";

impl Hello {
    pub fn ours(intro: u32) -> Self {
        static PROBE: LazyLock<u64> =
            LazyLock::new(|| (0..4).fold(0, |a, seed| a ^ dreamland_fight::sum::probe(seed, 240).rotate_left(seed)));
        Self {
            version: VERSION,
            rules: RULES,
            probe: *PROBE ^ u64::from(intro),
        }
    }

    fn write(self) -> Vec<u8> {
        let mut out = HELLO.to_vec();
        out.push(self.version);
        out.extend(self.rules.to_le_bytes());
        out.extend(self.probe.to_le_bytes());
        out
    }

    fn read(data: &[u8]) -> Option<Self> {
        let (version, rest) = data.strip_prefix(HELLO)?.split_first()?;
        let (rules, rest) = rest.split_first_chunk()?;
        Some(Self {
            version: *version,
            rules: u32::from_le_bytes(*rules),
            probe: u64::from_le_bytes(*rest.first_chunk()?),
        })
    }
}

/// Why it is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// They said bye.
    Left,
    /// The connection is gone.
    Lost,
    /// They have another version of the game. `newer` is theirs.
    Version { newer: bool },
    /// The two games did not agree any more, at this frame.
    Apart { frame: u32 },
}

pub struct Talk {
    wire: Box<dyn Wire>,
    /// Which fighter is ours: whoever made the invitation is the first.
    pub me: usize,
    ours: Hello,
    met: bool,
    /// Counts up with every fight.
    number: u8,
    /// The fighter each has picked for the next one, once ready.
    ready: [Option<Kind>; 2],
    stage: (u32, String),
    /// Its rules, once it is loaded here.
    arena: Arena,
    /// What they add up to for each of us. The inner nothing is a stage that cannot be had there.
    loaded: [Option<Option<u64>>; 2],
    round: Option<Round>,
    pause: (u32, bool),
    intro: u32,
    end: Option<End>,
}

impl Talk {
    /// `intro` is how many frames pass before anybody may move.
    pub fn new(wire: Box<dyn Wire>, me: usize, intro: u32) -> Self {
        Self::with(wire, me, intro, Hello::ours(intro))
    }

    /// As another version of the game would. For tests.
    pub fn with(mut wire: Box<dyn Wire>, me: usize, intro: u32, ours: Hello) -> Self {
        wire.send(How::Sure, ours.write());
        // The one that is built in, so everybody has it.
        let arena = Arena::floating();
        Self {
            wire,
            me,
            ours,
            met: false,
            number: 0,
            ready: [None; 2],
            stage: (0, "floating".into()),
            loaded: [Some(Some(checksum(&arena))); 2],
            arena,
            round: None,
            pause: (0, false),
            intro,
            end: None,
        }
    }

    fn say(&mut self, w: Word) {
        if let Ok(data) = postcard::to_allocvec(&w) {
            self.wire.send(How::Sure, data);
        }
    }

    /// Both have the same game.
    pub fn met(&self) -> bool {
        self.met
    }

    pub fn end(&self) -> Option<End> {
        self.end
    }

    pub fn round(&self) -> Option<&Round> {
        self.round.as_ref()
    }

    /// Counts up with every fight.
    pub fn number(&self) -> u8 {
        self.number
    }

    /// Who is ready for the next fight, and as whom.
    pub fn ready(&self) -> [Option<Kind>; 2] {
        self.ready
    }

    /// The name of the stage for the next fight. It comes from the other side: look for it among your own.
    pub fn stage(&self) -> &str {
        &self.stage.1
    }

    /// The stage still has to be loaded here. Say so with [`load`](Self::load).
    pub fn wants(&self) -> bool {
        self.loaded[self.me].is_none()
    }

    /// Whether both have the same stage, once that is known.
    pub fn same(&self) -> Option<bool> {
        let [a, b] = [self.loaded[0]?, self.loaded[1]?];
        Some(a.is_some() && a == b)
    }

    /// Only for whoever invited, and not once ready for the one that was chosen.
    pub fn choose(&mut self, name: &str) {
        let free = self.ready[0].is_none() || self.same() == Some(false);
        if self.me == 0 && self.met && self.end.is_none() && free && name != self.stage.1 {
            let n = self.stage.0.wrapping_add(1);
            self.say(Word::Stage { n, name: name.into() });
            self.turn_to(n, name.into());
        }
    }

    fn turn_to(&mut self, n: u32, name: String) {
        self.stage = (n, name);
        self.loaded = [None; 2];
        self.ready[0] = None;
    }

    /// The stage has been loaded here, or cannot be.
    pub fn load(&mut self, arena: Option<Arena>) {
        if self.end.is_some() || !self.wants() {
            return;
        }
        let sum = arena.as_ref().map(checksum);
        self.arena = arena.unwrap_or_default();
        self.loaded[self.me] = Some(sum);
        self.say(Word::Loaded { n: self.stage.0, sum });
        self.begin();
    }

    pub fn paused(&self) -> bool {
        self.pause.1
    }

    /// The other side has not been heard for a moment, or its game stands still.
    pub fn waiting(&self) -> bool {
        self.wire.asleep() || self.wire.quiet() > Duration::from_secs(3) || self.round.as_ref().is_some_and(|r| r.stuck > 40)
    }

    /// Their page is in the background, or something like it.
    pub fn asleep(&self) -> bool {
        self.wire.asleep()
    }

    /// Ready for the next fight. It begins as soon as both are, and have the stage.
    pub fn get_ready(&mut self, kind: Kind) {
        if self.met && self.end.is_none() && self.ready[self.me].is_none() && self.same() != Some(false) {
            self.ready[self.me] = Some(kind);
            let round = self.number.wrapping_add(1);
            self.say(Word::Ready { round, kind: kind.id() });
            self.begin();
        }
    }

    fn begin(&mut self) {
        if self.same() == Some(false) {
            self.ready[0] = None; // for another stage
        }
        if let ([Some(a), Some(b)], Some(true)) = (self.ready, self.same()) {
            self.number = self.number.wrapping_add(1);
            self.ready = [None; 2];
            self.pause = (0, false);
            self.round = Some(Round::new(self.arena.clone(), [a, b], self.me, self.intro));
        }
    }

    /// Either side may stop the fight for both, and either may let it go on.
    pub fn pause(&mut self, on: bool) {
        if self.round.is_some() && self.end.is_none() && on != self.pause.1 {
            self.pause = (self.pause.0 + 1, on);
            self.say(Word::Pause { n: self.pause.0, on });
        }
    }

    pub fn bye(&mut self) {
        if self.end.is_none() {
            self.say(Word::Bye);
            self.end = Some(End::Left);
        }
    }

    /// Hear what there is to hear. Often, whatever else is going on.
    pub fn poll(&mut self) {
        while let Some((how, data)) = self.wire.receive().filter(|_| self.end.is_none()) {
            match how {
                How::Sure if !self.met => self.greet(&data),
                How::Sure => match postcard::from_bytes(&data) {
                    Ok(w) => self.hear(w),
                    Err(e) => log::warn!("a word that makes no sense: {e}"),
                },
                How::Fast => {
                    // A packet of the last round may still be on its way.
                    if let (Some((n, data)), Some(r)) = (data.split_first(), &mut self.round)
                        && *n == self.number
                    {
                        r.receive(data);
                    }
                }
            }
        }
        if let Some(r) = &mut self.round {
            r.poll();
            if let (Some(frame), None) = (r.desync(), self.end) {
                self.say(Word::Apart { frame });
                self.end = Some(End::Apart { frame });
            }
        }
        if self.end.is_none() && (self.wire.closed() || self.wire.quiet() > LOST) {
            self.end = Some(End::Lost);
        }
        self.flush();
    }

    fn flush(&mut self) {
        if let Some(r) = &mut self.round {
            for data in r.outgoing() {
                let mut all = Vec::with_capacity(data.len() + 1);
                all.push(self.number);
                all.extend(data);
                self.wire.send(How::Fast, all);
            }
        }
    }

    fn greet(&mut self, data: &[u8]) {
        match Hello::read(data) {
            Some(h) if h == self.ours => self.met = true,
            theirs => {
                let of = |h: Hello| (h.version, h.rules);
                self.end = Some(End::Version {
                    newer: theirs.is_some_and(|h| of(h) > of(self.ours)),
                });
            }
        }
    }

    fn hear(&mut self, w: Word) {
        match w {
            Word::Stage { n, name } if self.me == 1 => self.turn_to(n, name),
            Word::Stage { .. } => {}
            Word::Loaded { n, sum } => {
                if n == self.stage.0 {
                    self.loaded[1 - self.me] = Some(sum);
                    self.begin();
                }
            }
            Word::Ready { round, kind } => {
                if let (Some(k), true) = (Kind::from_id(kind), round == self.number.wrapping_add(1)) {
                    self.ready[1 - self.me] = Some(k);
                    self.begin();
                }
            }
            // Both at once: stopping wins.
            Word::Pause { n, on } => {
                if n > self.pause.0 || (n == self.pause.0 && on) {
                    self.pause = (n, on);
                }
            }
            Word::Apart { frame } => self.end = Some(End::Apart { frame }),
            Word::Bye => self.end = Some(End::Left),
        }
    }

    /// One tick of the fight, with what is pressed here.
    pub fn tick(&mut self, mine: Input) -> Tick {
        self.poll();
        if self.paused() || self.end.is_some() {
            return Tick::default();
        }
        let done = self.round.as_mut().map(|r| r.tick(mine)).unwrap_or_default();
        self.flush();
        done
    }

    /// For tests.
    pub fn round_mut(&mut self) -> Option<&mut Round> {
        self.round.as_mut()
    }
}
