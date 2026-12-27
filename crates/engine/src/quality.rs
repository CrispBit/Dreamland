//! How much work the picture is. All of it is about the world only: with fewer points it is drawn into a
//! smaller picture of its own, and words and menus go over that as sharp as ever.

use crate::view::{Target, bloom};
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;
use serde::{Deserialize, Serialize};

pub fn plugin(app: &mut App) {
    app.init_resource::<Quality>()
        .add_systems(Update, ((switch, fit).chain(), shade, mow));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Shadows {
    High,
    Low,
    Off,
}

#[derive(Resource, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Quality {
    /// Points of the picture on each side, of those there are on the screen.
    pub scale: f32,
    pub shadows: Shadows,
    /// Smooth edges.
    pub smooth: bool,
    /// Bright things shine.
    pub glow: bool,
    /// The short grass on the ground.
    pub grass: bool,
}

impl Quality {
    pub const HIGH: Self = Self {
        scale: 1.0,
        shadows: Shadows::High,
        smooth: true,
        glow: true,
        grass: true,
    };
    pub const MEDIUM: Self = Self {
        scale: 0.85,
        shadows: Shadows::Low,
        ..Self::HIGH
    };
    pub const LOW: Self = Self {
        scale: 0.7,
        shadows: Shadows::Off,
        smooth: false,
        glow: false,
        grass: false,
    };
}

impl Default for Quality {
    fn default() -> Self {
        Self::HIGH
    }
}

/// A light that casts shadows if they are on. For a sun: in how many parts, and how far from the camera
/// the first of them and all of them reach.
#[derive(Component, Clone, Copy)]
pub enum Casts {
    Lamp,
    Sun { parts: usize, first: f32, far: f32 },
}

impl Casts {
    /// The shadows of a sun. WebGL has room for one part.
    pub fn sun(parts: usize, first: f32, far: f32) -> Self {
        if crate::WEBGL {
            Self::Sun {
                parts: 1,
                first,
                far: far.min(40.0),
            }
        } else {
            Self::Sun { parts, first, far }
        }
    }
}

/// Short grass, which can be left out.
#[derive(Component)]
pub struct Turf;

/// What shows the picture of the world when it has fewer points than the screen: a camera, and what it sees.
#[derive(Component)]
pub struct Canvas;

#[derive(Resource)]
struct Picture(Handle<Image>);

/// What we draw to: how many points it has, and how many of them are one unit of the interface.
fn outside(window: &Query<&Window, With<PrimaryWindow>>, shot: &Option<Res<Target>>, images: &Assets<Image>) -> (UVec2, f32) {
    match shot {
        Some(t) => (images.get(&t.0).map_or(UVec2::new(1600, 900), |i| i.size()), 1.0),
        None => window
            .single()
            .map_or((UVec2::new(1280, 720), 1.0), |w| (w.physical_size(), w.scale_factor())),
    }
}

fn points(size: UVec2, scale: f32) -> UVec2 {
    (size.as_vec2() * scale).round().as_uvec2().max(UVec2::splat(2))
}

fn blank(size: UVec2) -> Image {
    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None)
}

/// The world's camera counts in the same units as the screen, so whoever asks it where something is in the
/// picture need not know how many points that has.
fn into(picture: &Handle<Image>, scale: f32, unit: f32) -> RenderTarget {
    RenderTarget::Image(ImageRenderTarget {
        handle: picture.clone(),
        scale_factor: unit * scale,
    })
}

#[allow(clippy::too_many_arguments)]
fn switch(
    quality: Res<Quality>,
    mut done: Local<Option<Quality>>,
    cam: Single<Entity, With<Camera3d>>,
    canvas: Query<Entity, With<Canvas>>,
    window: Query<&Window, With<PrimaryWindow>>,
    shot: Option<Res<Target>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    if *done == Some(*quality) {
        return;
    }
    let was = done.replace(*quality);
    let mut e = commands.entity(*cam);
    e.insert(if quality.smooth { Msaa::Sample4 } else { Msaa::Off });
    if quality.glow {
        e.insert(bloom());
    } else {
        e.remove::<Bloom>();
    }
    if was.map_or(1.0, |w| w.scale) == quality.scale {
        return;
    }
    canvas.iter().for_each(|c| commands.entity(c).despawn());
    let screen = shot
        .as_ref()
        .map_or_else(RenderTarget::default, |t| RenderTarget::Image(t.0.clone().into()));
    if quality.scale >= 1.0 {
        commands.entity(*cam).insert((screen, IsDefaultUiCamera));
        commands.remove_resource::<Picture>();
        return;
    }
    let (size, unit) = outside(&window, &shot, &images);
    let picture = images.add(blank(points(size, quality.scale)));
    commands
        .entity(*cam)
        .remove::<IsDefaultUiCamera>()
        .insert(into(&picture, quality.scale, unit));
    let over = commands
        .spawn((
            Canvas,
            Camera2d,
            Camera { order: 1, ..default() },
            Msaa::Off,
            IsDefaultUiCamera,
            screen,
        ))
        .id();
    commands.spawn((
        Canvas,
        UiTargetCamera(over),
        // Under every word and every menu.
        GlobalZIndex(i32::MIN),
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        ImageNode::new(picture.clone()),
    ));
    commands.insert_resource(Picture(picture));
}

/// Keep the picture the shape of the window.
#[allow(clippy::too_many_arguments)]
fn fit(
    quality: Res<Quality>,
    picture: Option<ResMut<Picture>>,
    cam: Single<(Entity, &RenderTarget), With<Camera3d>>,
    mut shown: Query<&mut ImageNode, With<Canvas>>,
    window: Query<&Window, With<PrimaryWindow>>,
    shot: Option<Res<Target>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let Some(mut picture) = picture else { return };
    let (size, unit) = outside(&window, &shot, &images);
    let want = points(size, quality.scale);
    let same = |t: &RenderTarget| matches!(t, RenderTarget::Image(t) if t.scale_factor == unit * quality.scale);
    if images.get(&picture.0).is_some_and(|i| i.size() == want) && same(cam.1) {
        return;
    }
    let new = images.add(blank(want));
    commands.entity(cam.0).insert(into(&new, quality.scale, unit));
    shown.iter_mut().for_each(|mut n| n.image = new.clone());
    picture.0 = new;
}

#[allow(clippy::type_complexity)]
fn shade(
    quality: Res<Quality>,
    new: Query<(), Added<Casts>>,
    mut lights: Query<(
        &Casts,
        Option<&mut DirectionalLight>,
        Option<&mut CascadeShadowConfig>,
        Option<&mut PointLight>,
    )>,
    mut done: Local<Option<Shadows>>,
    mut commands: Commands,
) {
    let how = quality.shadows;
    if *done == Some(how) && new.is_empty() {
        return;
    }
    if done.replace(how) != Some(how) {
        commands.insert_resource(DirectionalLightShadowMap {
            size: if how == Shadows::High { 2048 } else { 1024 },
        });
    }
    for (casts, sun, cascades, lamp) in &mut lights {
        match *casts {
            Casts::Lamp => {
                if let Some(mut l) = lamp {
                    l.shadow_maps_enabled = how == Shadows::High;
                }
            }
            Casts::Sun { parts, first, far } => {
                if let Some(mut l) = sun {
                    l.shadow_maps_enabled = how != Shadows::Off;
                }
                if let Some(mut c) = cascades {
                    let low = how == Shadows::Low;
                    *c = CascadeShadowConfigBuilder {
                        num_cascades: if low { parts.min(2) } else { parts },
                        first_cascade_far_bound: first,
                        maximum_distance: if low { far.min(45.0) } else { far },
                        ..default()
                    }
                    .build();
                }
            }
        }
    }
}

fn mow(quality: Res<Quality>, new: Query<(), Added<Turf>>, mut turf: Query<&mut Visibility, With<Turf>>) {
    if quality.is_changed() || !new.is_empty() {
        let want = if quality.grass { Visibility::Inherited } else { Visibility::Hidden };
        turf.iter_mut().for_each(|mut v| {
            v.set_if_neq(want);
        });
    }
}
