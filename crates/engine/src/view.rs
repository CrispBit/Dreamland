//! What the picture is drawn with and where it goes.

use crate::level::part::Sky;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::ColorGrading;

/// Draw it as a GameCube would have.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct Retro(pub bool);

/// Draw to this picture instead of a window.
#[derive(Resource)]
pub struct Target(pub Handle<Image>);

/// The tone curve is gentle to bright light and leaves the rest a little grey: this gives the middle
/// its depth and colour back. Most at dusk, where there is little of either. Day and lamplight only
/// need a touch, or the grass turns to paint and the corners go black.
pub fn grade(sky: Sky) -> ColorGrading {
    let (colour, dark, middle, bright) = match sky {
        Sky::Storm => (1.12, 1.08, 1.14, 1.06),
        Sky::Day => (0.96, 1.0, 1.10, 1.04),
        Sky::Plain => (1.0, 1.0, 1.05, 1.0),
    };
    let mut g = ColorGrading::default();
    g.global.post_saturation = colour;
    g.shadows.contrast = dark;
    g.midtones.contrast = middle;
    g.highlights.contrast = bright;
    g
}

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
