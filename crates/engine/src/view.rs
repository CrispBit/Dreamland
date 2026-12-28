//! What the picture is drawn with and where it goes.

use crate::level::part::Sky;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::ColorGrading;

/// Draw to this picture instead of a window.
#[derive(Resource)]
pub struct Target(pub Handle<Image>);

/// The tone curve is gentle to bright light and leaves the rest a little grey: this gives the middle
/// its depth and colour back. Most at dusk, where there is little of either. Day and lamplight only
/// need a touch, or the grass turns to paint and the corners go black.
pub fn grade(sky: Sky) -> ColorGrading {
    // Bevy 0.20 takes the highlights' contrast where shadows turn into the middle. If the two differ, there is
    // a line round everything of that brightness, so they are one.
    let (colour, ends, middle) = match sky {
        Sky::Storm => (1.12, 1.07, 1.14),
        Sky::Day => (0.90, 1.04, 1.13),
        Sky::Plain => (0.97, 1.0, 1.06),
    };
    let mut g = ColorGrading::default();
    g.global.post_saturation = colour;
    g.shadows.contrast = ends;
    g.midtones.contrast = middle;
    g.highlights.contrast = ends;
    g
}

/// How the camera turns light into colours.
pub fn finish() -> impl Bundle {
    (Tonemapping::TonyMcMapface, DebandDither::Enabled, bloom())
}

pub fn bloom() -> Bloom {
    Bloom {
        intensity: 0.22,
        ..Bloom::NATURAL
    }
}
