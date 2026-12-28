//! How much work the picture is. All of it is about the world only: with fewer points it is drawn into a
//! smaller picture of its own, and words and menus go over that as sharp as ever.

use crate::view::{Target, bloom};
use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::light::{ShadowFilteringMethod, VolumetricFog};
use bevy::pbr::{ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;
use serde::{Deserialize, Serialize};

pub fn plugin(app: &mut App) {
    app.init_resource::<Quality>()
        .init_resource::<RayCard>()
        .add_systems(Startup, find)
        .add_systems(Update, ((switch, fit).chain(), shade, mow))
        .init_resource::<Focus>()
        .add_systems(PostUpdate, focus)
        .add_systems(PostUpdate, cut.after(TransformSystems::Propagate));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Shadows {
    High,
    Low,
    Off,
}

/// How edges are made smooth.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Edges {
    /// NVIDIA's DLSS, where there is a card for it, and [`Edges::Temporal`] anywhere else.
    Dlss(Dlaa),
    /// Out of many pictures: thin leaves and far edges hold still.
    Temporal,
    /// In each picture by itself: nothing trails behind, but thin things shimmer.
    Smaa,
    Off,
}

/// How many points DLSS makes the picture out of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Dlaa {
    /// As many as it shows.
    Native,
    Quality,
    Balanced,
    Performance,
}

/// Metres to what is meant to be looked at, while somebody tells a story. Nothing in a fight is out of focus.
#[derive(Resource, Default, PartialEq)]
pub struct Focus(pub Option<f32>);

/// Whether this computer has DLSS. It takes a build with the feature `dlss`, an RTX card, and Vulkan.
#[derive(Resource, Clone, Copy, Default, PartialEq)]
pub struct Dlss(pub bool);

/// Whether this computer can follow rays of light: an RTX card, or another that is made for it.
#[derive(Resource, Clone, Copy, Default, PartialEq)]
pub struct RayCard(pub bool);

/// Before Bevy's own plugins: DLSS has to be there when the graphics card is opened.
pub fn before(app: &mut App) {
    #[cfg(feature = "dlss")]
    app.insert_resource(bevy::anti_alias::dlss::DlssProjectId(bevy::asset::uuid::Uuid::from_u128(
        0xfe35_3abe_d0d2_4d00_a6aa_d3f2_d8e0_90e6,
    )));
    app.init_resource::<Dlss>();
}

#[derive(Resource, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Quality {
    /// Lines of points the world is drawn with. 0, or more than there are on the screen: as many as there are.
    pub lines: u32,
    pub shadows: Shadows,
    pub edges: Edges,
    /// Bright things shine.
    pub glow: bool,
    /// The short grass on the ground.
    pub grass: bool,
    /// Shade in corners, in folds and right under feet.
    pub corners: bool,
    /// Follow rays of light, where there is a card for it: what shines on what, and what is mirrored in what.
    pub rays: bool,
    /// Light that shows in the air.
    pub shafts: bool,
    /// Out of focus, what nobody is meant to look at. Only while people talk.
    pub focus: bool,
}

impl Quality {
    pub const HIGH: Self = Self {
        lines: 0,
        shadows: Shadows::High,
        edges: Edges::Dlss(Dlaa::Quality),
        glow: true,
        grass: true,
        corners: true,
        rays: true,
        shafts: true,
        focus: true,
    };
    pub const MEDIUM: Self = Self {
        lines: 1080,
        shadows: Shadows::Low,
        rays: false,
        shafts: false,
        ..Self::HIGH
    };
    pub const LOW: Self = Self {
        lines: 720,
        shadows: Shadows::Off,
        edges: Edges::Off,
        glow: false,
        grass: false,
        corners: false,
        rays: false,
        shafts: false,
        focus: false,
    };
}

impl Default for Quality {
    fn default() -> Self {
        Self::HIGH
    }
}

impl Edges {
    /// What it comes to on this computer.
    pub fn here(self, dlss: Dlss) -> Self {
        if matches!(self, Self::Dlss(_)) && !dlss.0 {
            Self::Temporal
        } else {
            self
        }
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

fn find(
    #[cfg(feature = "dlss")] there: Option<Res<bevy::anti_alias::dlss::DlssSuperResolutionSupported>>,
    mut dlss: ResMut<Dlss>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    mut card: ResMut<RayCard>,
) {
    #[cfg(feature = "dlss")]
    dlss.set_if_neq(Dlss(there.is_some()));
    #[cfg(not(feature = "dlss"))]
    dlss.set_if_neq(Dlss(false));
    #[cfg(not(target_arch = "wasm32"))]
    card.set_if_neq(RayCard(device.is_some_and(|d| crate::rays::able(&d))));
    #[cfg(target_arch = "wasm32")]
    let _ = (device, &mut card);
    info!("DLSS: {}, rays: {}", dlss.0, card.0);
}

fn switch(
    quality: Res<Quality>,
    dlss: Res<Dlss>,
    card: Res<RayCard>,
    mut done: Local<Option<(Quality, Dlss, RayCard)>>,
    cam: Single<Entity, With<Camera3d>>,
    mut commands: Commands,
) {
    let now = (*quality, *dlss, *card);
    if done.replace(now) == Some(now) {
        return;
    }
    let mut e = commands.entity(*cam);
    // WebGL draws everything once, and smooths edges while it does. Elsewhere there is a pass before that
    // for depth, which does not go with that, so edges are found and smoothed afterwards.
    if crate::WEBGL {
        e.insert(if quality.edges == Edges::Off { Msaa::Off } else { Msaa::Sample4 });
    } else {
        e.insert((Msaa::Off, DepthPrepass, NormalPrepass));
        e.remove::<(
            Smaa,
            TemporalAntiAliasing,
            TemporalJitter,
            MipBias,
            MotionVectorPrepass,
            ContrastAdaptiveSharpening,
        )>();
        #[cfg(feature = "dlss")]
        e.remove::<bevy::anti_alias::dlss::Dlss>();
        let edges = quality.edges.here(*dlss);
        match edges {
            #[cfg(feature = "dlss")]
            Edges::Dlss(points) => {
                use bevy::anti_alias::dlss::DlssPerfQualityMode as Mode;
                e.insert(bevy::anti_alias::dlss::Dlss::<bevy::anti_alias::dlss::DlssSuperResolutionFeature> {
                    perf_quality_mode: match points {
                        Dlaa::Native => Mode::Dlaa,
                        Dlaa::Quality => Mode::Quality,
                        Dlaa::Balanced => Mode::Balanced,
                        Dlaa::Performance => Mode::Performance,
                    },
                    ..default()
                });
            }
            #[cfg(not(feature = "dlss"))]
            Edges::Dlss(_) => {}
            Edges::Temporal => {
                e.insert(TemporalAntiAliasing::default());
            }
            Edges::Smaa => {
                e.insert(Smaa { preset: SmaaPreset::Ultra });
            }
            Edges::Off => {}
        }
        // DLSS is sharp by itself.
        if matches!(edges, Edges::Temporal | Edges::Smaa) {
            // Smoothing softens the picture a little, so it is sharpened as much.
            e.insert(ContrastAdaptiveSharpening {
                sharpening_strength: if edges == Edges::Temporal { 0.5 } else { 0.3 },
                ..default()
            });
        }
        let rays = quality.rays && card.0;
        #[cfg(not(target_arch = "wasm32"))]
        if rays {
            e.insert((crate::rays::Rays::default(), MotionVectorPrepass));
        } else {
            e.remove::<crate::rays::Rays>();
        }
        e.remove::<(ContactShadows, ScreenSpaceAmbientOcclusion)>();
        if quality.corners {
            e.insert(ContactShadows {
                linear_steps: 20,
                thickness: 0.12,
                length: 0.22,
            });
        }
        if quality.corners || rays {
            // Not in a browser yet. The rays come to the materials in its place.
            if cfg!(not(target_arch = "wasm32")) {
                e.insert(ScreenSpaceAmbientOcclusion {
                    quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Ultra,
                    radius: 0.9,
                    constant_object_thickness: 0.3,
                });
            }
        }
        // Whoever puts many pictures together can have another part of each shadow from every one.
        e.insert(match edges {
            Edges::Dlss(_) | Edges::Temporal => ShadowFilteringMethod::Temporal,
            _ => ShadowFilteringMethod::Gaussian,
        });
        if quality.shafts {
            e.insert(VolumetricFog {
                ambient_intensity: 0.0,
                step_count: 48,
                ..default()
            });
        } else {
            e.remove::<VolumetricFog>();
        }
    }
    if quality.glow {
        e.insert(bloom());
    } else {
        e.remove::<Bloom>();
    }
}

fn focus(quality: Res<Quality>, at: Res<Focus>, cam: Single<(Entity, Option<&mut DepthOfField>), With<Camera3d>>, mut commands: Commands) {
    let (cam, lens) = cam.into_inner();
    let want = at.0.filter(|_| quality.focus && !crate::WEBGL);
    match (want, lens) {
        (Some(d), Some(mut lens)) => {
            if lens.focal_distance != d {
                lens.focal_distance = d;
            }
        }
        (Some(d), None) => {
            commands.entity(cam).insert(DepthOfField {
                mode: DepthOfFieldMode::Bokeh,
                focal_distance: d,
                aperture_f_stops: 1.0,
                max_circle_of_confusion_diameter: 24.0,
                max_depth: 60.0,
                ..default()
            });
        }
        (None, Some(_)) => {
            commands.entity(cam).remove::<DepthOfField>();
        }
        (None, None) => {}
    }
}

/// When the camera jumps, the pictures before have nothing to do with the next one. Without this they would
/// show through it for a moment.
#[allow(clippy::type_complexity)]
fn cut(
    cam: Single<(&GlobalTransform, Option<&mut TemporalAntiAliasing>), With<Camera3d>>,
    #[cfg(feature = "dlss")] mut dlss: Query<&mut bevy::anti_alias::dlss::Dlss>,
    mut last: Local<Option<GlobalTransform>>,
) {
    let (now, taa) = cam.into_inner();
    let Some(before) = last.replace(*now) else { return };
    let jumped = before.translation().distance(now.translation()) > 1.5 || before.forward().dot(*now.forward()) < 0.94;
    if !jumped {
        return;
    }
    if let Some(mut taa) = taa {
        taa.reset = true;
    }
    #[cfg(feature = "dlss")]
    dlss.iter_mut().for_each(|mut d| d.reset = true);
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
            size: match how {
                Shadows::High if !crate::WEBGL => 4096,
                Shadows::High => 2048,
                _ => 1024,
            },
        });
    }
    for (casts, sun, cascades, lamp) in &mut lights {
        match *casts {
            Casts::Lamp => {
                if let Some(mut l) = lamp {
                    l.shadow_maps_enabled = how == Shadows::High;
                    l.contact_shadows_enabled = how == Shadows::High;
                }
            }
            Casts::Sun { parts, first, far } => {
                if let Some(mut l) = sun {
                    l.shadow_maps_enabled = how != Shadows::Off;
                    // A little larger than the real sun, so it shows.
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        l.soft_shadow_size = (how == Shadows::High).then_some(0.016);
                    }
                    l.contact_shadows_enabled = how != Shadows::Off;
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
