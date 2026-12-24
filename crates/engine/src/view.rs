//! What the picture is drawn with and where it goes.

use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

/// Draw it as a GameCube would have.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct Retro(pub bool);

/// Draw to this picture instead of a window.
#[derive(Resource)]
pub struct Target(pub Handle<Image>);

/// The modern look of the camera. Retro mode takes it off.
pub fn finish() -> impl Bundle {
    (
        Tonemapping::TonyMcMapface,
        DebandDither::Enabled,
        Bloom {
            intensity: 0.22,
            ..Bloom::NATURAL
        },
    )
}
