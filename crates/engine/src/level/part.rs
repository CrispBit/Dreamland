//! What a level is made of. In Blender you put these on objects with Skein, and the game reads them
//! back from the exported file.
//!
//! A part that needs a volume (`Solid`, `Zone`, `Exit`, `Reset`) takes it from its object: a cube
//! empty is a box, turned any way you like, and a mesh is its own shape, which must be convex for a
//! `Solid`. Names are the names of the objects.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Something you cannot walk through.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Solid {
    /// You can jump off its sides, if they are tall enough.
    pub wall_jump: bool,
    /// The camera stays out of it.
    pub blocks_camera: bool,
    /// You can hang from its top edge and climb up. Turn it off where the top cannot be seen.
    pub ledge: bool,
}

impl Default for Solid {
    fn default() -> Self {
        Self {
            wall_jump: true,
            blocks_camera: true,
            ledge: true,
        }
    }
}

/// A mesh to walk on: hills, paths, stairs. Any shape, seen from above.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Ground {}

/// A place with a name. Everyone starts at the one called `start`, facing the way it does (+Y in Blender).
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Spot {}

/// Something happens when you walk in. The event is what doors, and the story, listen for.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Zone {
    pub event: String,
    /// Only the first time.
    pub once: bool,
}

/// Leads to another level.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Exit {
    pub level: String,
    /// Where you come out there.
    pub spot: String,
}

impl Default for Exit {
    fn default() -> Self {
        Self {
            level: String::new(),
            spot: "start".into(),
        }
    }
}

/// Puts you back at a spot: water, a pit, anywhere you should not be.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Reset {
    pub spot: String,
}

impl Default for Reset {
    fn default() -> Self {
        Self { spot: "start".into() }
    }
}

/// Turns about its own origin to open. Solids inside it are gone while it stands open.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Door {
    /// Degrees, against the clock seen from above.
    pub turn: f32,
    pub seconds: f32,
    /// The event that opens it. Empty: it opens when you come near.
    pub opens_on: String,
}

impl Default for Door {
    fn default() -> Self {
        Self {
            turn: 100.0,
            seconds: 0.8,
            opens_on: String::new(),
        }
    }
}

/// Turns in the air until somebody takes it, and then it is an event.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Item {
    pub event: String,
}

/// Only for collision: never drawn. The exporter adds it to objects shown as wire or bounds.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Hidden {}

/// A flat round place in a level where a fight can break out. Its origin is the middle of the floor.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Ring {
    pub radius: f32,
}

impl Default for Ring {
    fn default() -> Self {
        Self { radius: 10.5 }
    }
}

/// The main floor of a battle stage, round, its middle at the origin of the level. A level with one of
/// these is for fighting on, not for walking about.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Stage {
    pub radius: f32,
    /// You can hang from its edge.
    pub ledge: bool,
    /// How far out, up and down a fighter is lost.
    pub side: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            radius: 11.0,
            ledge: true,
            side: 27.0,
            top: 21.0,
            bottom: 13.0,
        }
    }
}

/// A round platform over a battle stage that you can jump up through. Its origin is the middle of the top.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Platform {
    pub radius: f32,
    /// You can hang from its edge, if you push toward it.
    pub ledge: bool,
}

impl Default for Platform {
    fn default() -> Self {
        Self { radius: 2.3, ledge: true }
    }
}

#[derive(Reflect, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum Sky {
    /// Just the backdrop colour.
    #[default]
    Plain,
    /// Night clouds and a low sun.
    Storm,
    /// Day over the jungle.
    Day,
}

/// The light and air of a level. Goes on the scene. Colours are red, green and blue from 0 to 1.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Air {
    pub sky: Sky,
    /// Behind everything, and what the fog fades to.
    pub backdrop: Vec3,
    pub ambient: Vec3,
    pub ambient_brightness: f32,
    /// How much the sky lights things and shows in metal.
    pub reflections: f32,
    pub ray_fill: f32,
    /// How far you can see, in metres. 0 for no fog.
    pub fog: f32,
    /// The loop in `assets/music` to play, without its ending.
    pub music: String,
    /// Below this height you are put back at the last spot.
    pub bottom: f32,
}

impl Default for Air {
    fn default() -> Self {
        Self {
            sky: Sky::Day,
            backdrop: Vec3::new(0.50, 0.62, 0.66),
            ambient: Vec3::new(0.80, 0.90, 1.0),
            ambient_brightness: 130.0,
            reflections: 1500.0,
            ray_fill: -1.0,
            fog: 120.0,
            music: "jungle".into(),
            bottom: -14.0,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Air {
    pub(crate) fn ray_fill(&self) -> f32 {
        if (0.0..=1.0).contains(&self.ray_fill) {
            return self.ray_fill;
        }
        match self.sky {
            Sky::Plain => 0.4,
            Sky::Storm => 0.55,
            Sky::Day => 0.75,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.register_type::<Solid>()
        .register_type::<Ground>()
        .register_type::<Spot>()
        .register_type::<Zone>()
        .register_type::<Exit>()
        .register_type::<Reset>()
        .register_type::<Door>()
        .register_type::<Item>()
        .register_type::<Hidden>()
        .register_type::<Ring>()
        .register_type::<Stage>()
        .register_type::<Platform>()
        .register_type::<Air>();
}
