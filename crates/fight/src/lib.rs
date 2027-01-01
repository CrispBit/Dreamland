//! Dreamland's fight, with no engine attached.
//!
//! One call to [`World::step`] is one frame at 60 Hz. The same starting seed and the same inputs
//! always give the same fight, which is what makes replays and agent training possible.

use serde::{Deserialize, Serialize};

pub mod ball;
pub mod body;
pub mod bot;
pub mod clip;
pub mod data;
pub mod ecb;
pub mod fighter;
pub mod num;
pub mod pose;
pub mod replay;
mod robot;
pub mod shape;
pub mod skeleton;
pub mod stage;
pub mod sum;
pub mod world;

pub use data::{Kind, Move, U};
pub use fighter::{Action, Fighter};
pub use glam::{Vec2, Vec3};
pub use replay::Replay;
pub use stage::Arena;
pub use world::{Event, Projectile, World};

/// Buttons are a bit set so an input is five bytes.
pub mod button {
    pub const ATTACK: u8 = 1;
    pub const SPECIAL: u8 = 2;
    pub const JUMP: u8 = 4;
    pub const SHIELD: u8 = 8;
    pub const GRAB: u8 = 16;
    /// Fast fall, drop through platforms, sink while flying, low attacks.
    pub const DOWN: u8 = 32;
    /// Walk with attack, or a C stick set to tilt. The stick keeps its full range for aiming.
    pub const TILT: u8 = 64;
    /// Another shield key went down while one was held: a new press, and the shield stays up.
    pub const RESHIELD: u8 = 128;
}

/// What one player does on one frame. `stick` is in world space (x, z), already turned by the
/// camera, so a replay does not depend on where the camera was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub stick: [i8; 2],
    /// Right stick: up and down pick high and low attacks, left and right are the sides of the
    /// picture, whichever way the fighter looks.
    pub cstick: [i8; 2],
    pub buttons: u8,
}

impl Input {
    pub fn new(stick: Vec2, cstick: Vec2, buttons: u8) -> Self {
        let q = |v: Vec2| {
            let v = v.clamp_length_max(1.0) * 127.0;
            [v.x.round() as i8, v.y.round() as i8]
        };
        Self {
            stick: q(stick),
            cstick: q(cstick),
            buttons,
        }
    }

    fn axis(a: [i8; 2]) -> Vec2 {
        let v = Vec2::new(a[0] as f32, a[1] as f32) / 127.0;
        if v.length() < 0.25 { Vec2::ZERO } else { v.clamp_length_max(1.0) }
    }

    pub fn stick(&self) -> Vec2 {
        Self::axis(self.stick)
    }

    pub fn cstick(&self) -> Vec2 {
        Self::axis(self.cstick)
    }

    /// A quick tap between ticks has to reach the same distance as a held stick.
    pub fn c_active(c: Vec2) -> bool {
        c.length_squared() > 0.36
    }

    pub fn held(&self, b: u8) -> bool {
        self.buttons & b != 0
    }
}
