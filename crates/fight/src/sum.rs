//! One number for the whole state of a fight, so that two machines can tell whether they still agree.

use crate::bot::{Bot, Level, Policy};
use crate::{Input, Kind, World};
use postcard::ser_flavors::Flavor;
use serde::Serialize;

/// FNV-1a over everything that is written, without keeping any of it.
struct Fnv(u64);

impl Flavor for Fnv {
    type Output = u64;

    fn try_push(&mut self, byte: u8) -> postcard::Result<()> {
        self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        Ok(())
    }

    fn finalize(self) -> postcard::Result<u64> {
        Ok(self.0)
    }
}

/// Every field counts, down to the last bit of every number.
pub fn checksum(state: &impl Serialize) -> u64 {
    postcard::serialize_with_flavor(state, Fnv(0xcbf2_9ce4_8422_2325)).unwrap_or(0)
}

/// Plays a short fight by a script and adds up every frame of it. Two builds with the same answer play
/// by the same rules, and count the same way. Odd seeds mash the buttons, even ones are bots.
pub fn probe(seed: u32, frames: u32) -> u64 {
    const KINDS: [Kind; 3] = [Kind::Third, Kind::Robot, Kind::Flyer];
    let pick = |n: u32| KINDS[(n % 3) as usize];
    let mut w = World::new([pick(seed / 2), pick(seed / 6)]);
    let mut bots = [1, 2].map(|k| Bot::new(Level::Hard, seed.wrapping_mul(977).wrapping_add(k)));
    let mut rand = seed.wrapping_mul(0x9e37_79b9) | 1;
    let mut held = [Input::default(); 2];
    let mut all = 0;
    for _ in 0..frames {
        for (i, held) in held.iter_mut().enumerate() {
            if seed.is_multiple_of(2) {
                *held = bots[i].act(&w, i);
                continue;
            }
            rand ^= rand << 13;
            rand ^= rand >> 17;
            rand ^= rand << 5;
            if rand.is_multiple_of(7) {
                let [a, b, c, d] = (rand >> 3).to_le_bytes();
                *held = Input {
                    stick: [a as i8, b as i8],
                    cstick: if rand.is_multiple_of(3) { [c as i8, d as i8] } else { [0, 0] },
                    buttons: (rand >> 11) as u8 & (rand >> 19) as u8,
                };
            }
        }
        w.step(held);
        all = checksum(&(all, &w));
    }
    all
}
