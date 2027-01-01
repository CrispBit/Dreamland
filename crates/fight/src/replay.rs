//! Recorded matches: who fought, and what both players pressed. Because the fight is
//! deterministic that is enough to rebuild every frame, so this is also the training data.

use crate::stage::{Arena, Stage};
use crate::{Input, Kind, World};

const MAGIC: &[u8; 4] = b"DLR3";
/// Raise this whenever frame data or rules change: old inputs no longer give the old fight.
pub const RULES: u32 = 41;

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub rules: u32,
    pub arena: Arena,
    pub kinds: [Kind; 2],
    pub frames: Vec<[Input; 2]>,
}

impl Replay {
    pub fn new(arena: Arena, kinds: [Kind; 2]) -> Self {
        Self {
            rules: RULES,
            arena,
            kinds,
            frames: vec![],
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(40 + self.frames.len() * 10);
        out.extend(MAGIC);
        out.extend(self.rules.to_le_bytes());
        self.arena.write(&mut out);
        out.extend(self.kinds.map(Kind::id));
        out.extend((self.frames.len() as u32).to_le_bytes());
        for i in self.frames.iter().flatten() {
            out.extend([i.stick[0] as u8, i.stick[1] as u8, i.cstick[0] as u8, i.cstick[1] as u8, i.buttons]);
        }
        out
    }

    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let rest = data.strip_prefix(MAGIC)?;
        let (rules, rest) = rest.split_first_chunk::<4>()?;
        let (arena, rest) = Stage::read(rest)?;
        let (kinds, rest) = rest.split_first_chunk::<2>()?;
        let (n, rest) = rest.split_first_chunk::<4>()?;
        let n = u32::from_le_bytes(*n) as usize;
        if rest.len() != n.checked_mul(10)? {
            return None;
        }
        let read = |c: &[u8]| Input {
            stick: [c[0] as i8, c[1] as i8],
            cstick: [c[2] as i8, c[3] as i8],
            buttons: c[4],
        };
        Some(Self {
            rules: u32::from_le_bytes(*rules),
            arena: arena.into(),
            kinds: [Kind::from_id(kinds[0])?, Kind::from_id(kinds[1])?],
            frames: rest.chunks_exact(10).map(|c| [read(&c[..5]), read(&c[5..])]).collect(),
        })
    }

    /// Run the match again, calling `each` after every frame.
    pub fn play(&self, mut each: impl FnMut(&World)) -> World {
        let mut w = World::at(self.arena.clone(), self.kinds);
        for f in &self.frames {
            w.step(*f);
            each(&w);
        }
        w
    }
}
