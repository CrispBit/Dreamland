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
    /// Lines of points the world is drawn with. 0, or more than there are on the screen: as many as there are.
    pub lines: u32,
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
        lines: 0,
        shadows: Shadows::High,
        smooth: true,
        glow: true,
        grass: true,
    };
    pub const MEDIUM: Self = Self {
        lines: 1080,
        shadows: Shadows::Low,
        ..Self::HIGH
    };
    pub const LOW: Self = Self {
        lines: 720,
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

/// So many lines of points, in the shape of the screen, if that is fewer than the screen has.
pub fn points(size: UVec2, lines: u32) -> Option<UVec2> {
    let wide = (size.x * lines + size.y / 2) / size.y.max(1);
    (0 < lines && lines < size.y).then_some(UVec2::new(wide.max(2), lines.max(2)))
}

fn blank(size: UVec2) -> Image {
    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None)
}

/// The world's camera counts in the same units as the screen, so whoever asks it where something is in the
/// picture need not know how many points that has.
fn into(picture: &Handle<Image>, points: UVec2, size: UVec2, unit: f32) -> RenderTarget {
    RenderTarget::Image(ImageRenderTarget {
        handle: picture.clone(),
        scale_factor: unit * points.y as f32 / size.y as f32,
    })
}

fn switch(quality: Res<Quality>, mut done: Local<Option<Quality>>, cam: Single<Entity, With<Camera3d>>, mut commands: Commands) {
    if done.replace(*quality) == Some(*quality) {
        return;
    }
    let mut e = commands.entity(*cam);
    e.insert(if quality.smooth { Msaa::Sample4 } else { Msaa::Off });
    if quality.glow {
        e.insert(bloom());
    } else {
        e.remove::<Bloom>();
    }
}

/// Keep the picture as large as it should be, and in the shape of the window. If that is as large as the
/// window itself, there is none.
#[allow(clippy::too_many_arguments)]
fn fit(
    quality: Res<Quality>,
    picture: Option<ResMut<Picture>>,
    cam: Single<(Entity, &RenderTarget), With<Camera3d>>,
    mut shown: Query<&mut ImageNode, With<Canvas>>,
    canvas: Query<Entity, With<Canvas>>,
    window: Query<&Window, With<PrimaryWindow>>,
    shot: Option<Res<Target>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let (size, unit) = outside(&window, &shot, &images);
    let screen = || {
        shot.as_ref()
            .map_or_else(RenderTarget::default, |t| RenderTarget::Image(t.0.clone().into()))
    };
    let Some(want) = points(size, quality.lines) else {
        if picture.is_some() {
            canvas.iter().for_each(|c| commands.entity(c).despawn());
            commands.entity(cam.0).insert((screen(), IsDefaultUiCamera));
            commands.remove_resource::<Picture>();
        }
        return;
    };
    if let Some(mut picture) = picture {
        let there = images.get(&picture.0).is_some_and(|i| i.size() == want);
        let as_it_is = into(&picture.0, want, size, unit);
        let same = |a: &RenderTarget, b: &RenderTarget| match (a, b) {
            (RenderTarget::Image(a), RenderTarget::Image(b)) => a.scale_factor == b.scale_factor,
            _ => false,
        };
        if !there || !same(cam.1, &as_it_is) {
            picture.0 = images.add(blank(want));
            commands.entity(cam.0).insert(into(&picture.0, want, size, unit));
            shown.iter_mut().for_each(|mut n| n.image = picture.0.clone());
        }
        return;
    }
    let picture = images.add(blank(want));
    commands
        .entity(cam.0)
        .remove::<IsDefaultUiCamera>()
        .insert(into(&picture, want, size, unit));
    let over = commands
        .spawn((
            Canvas,
            Camera2d,
            Camera { order: 1, ..default() },
            Msaa::Off,
            IsDefaultUiCamera,
            screen(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_has_the_shape_of_the_screen() {
        let full = UVec2::new(2560, 1440);
        assert_eq!(points(full, 1080), Some(UVec2::new(1920, 1080)));
        assert_eq!(points(full, 720), Some(UVec2::new(1280, 720)));
        // Nothing to gain by drawing more than can be shown.
        for lines in [0, 1440, 2160] {
            assert_eq!(points(full, lines), None);
        }
        assert_eq!(points(UVec2::new(3440, 1440), 1080), Some(UVec2::new(2580, 1080)));
        assert_eq!(points(UVec2::ZERO, 720), None);
    }
}
