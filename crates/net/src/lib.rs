//! Two players, two machines, one fight. Without Bevy.
//!
//! - [`round`] runs one fight with rollback (GGRS), and [`ledger`] works out what to show when the past
//!   changes. Neither knows how anything gets to the other side.
//! - [`talk`] is everything two connected players say to each other: versions, who fights as what,
//!   ready, pause, bye. It needs a [`Wire`].
//! - [`link`] is the real wire: WebRTC, straight from one to the other, set up by swapping two codes
//!   ([`code`]). [`rough`] is a bad connection on purpose, for tests.

pub mod code;
pub mod ledger;
pub mod link;
pub mod rough;
pub mod round;
pub mod talk;

use std::time::Duration;

pub use link::Link;
pub use talk::{End, Talk};

/// How we talk. Raise it whenever a code, a [`talk::Word`] or anything about [`round`] changes, or when
/// GGRS does. What is fought by has its own number, `dreamland_fight::replay::RULES`.
pub const VERSION: u8 = 2;

/// Asked what our own address looks like from outside, which a code has to say. It learns that address
/// and the time, nothing else: no fight, code or name ever goes there.
pub const STUN: &str = "stun:stun.cloudflare.com:3478";

/// A connection that is up.
pub trait Wire: Send + Sync {
    /// `Sure` arrives, in order. `Fast` may be lost, late, doubled or out of order.
    fn send(&mut self, how: How, data: Vec<u8>);
    fn receive(&mut self) -> Option<(How, Vec<u8>)>;
    /// The connection is gone for good.
    fn closed(&self) -> bool;
    /// For how long nothing at all has come from the other side. A live connection is never quiet for
    /// more than a second or two.
    fn quiet(&self) -> Duration;
    /// The other side is there, but its game stands still: a page in the background, mostly.
    fn asleep(&self) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    Sure,
    Fast,
}
