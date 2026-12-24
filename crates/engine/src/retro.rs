//! Retro mode: the game as a GameCube might have drawn it. Low-polygon models with small block
//! compressed textures (`art/retro.py`), light worked out at the corners of the triangles
//! (`retro_vertex.wesl`), and a 480-line picture sent through that console's video output
//! (`video.wesl`), the score plates included.

use crate::view::{Retro, Target, finish};
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::light::{DirectionalLightShadowMap, ShadowFilteringMethod};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Video>::default())
        .add_systems(Update, (switch, fit).chain());
}

const LINES: f32 = 480.0;

/// Where a model is, in the look that is on.
pub fn model(name: &str, retro: bool) -> String {
    if retro {
        format!("models/retro/{name}.glb")
    } else {
        format!("models/{name}.glb")
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Video {
    #[texture(0)]
    picture: Handle<Image>,
}

impl UiMaterial for Video {
    fn fragment_shader() -> ShaderRef {
        "shaders/video.wesl".into()
    }
}

/// The television: a second camera, and the picture it shows.
#[derive(Component)]
pub struct Television;

#[derive(Resource)]
struct Picture(Handle<Image>);

fn blank(size: UVec2) -> Image {
    let lines = LINES as u32;
    let wide = (LINES * size.x as f32 / size.y.max(1) as f32 / 2.0).round() as u32 * 2;
    Image::new_target_texture(wide.max(2), lines, TextureFormat::Rgba8UnormSrgb, None)
}

/// The real size of what we draw to.
fn outside(window: &Query<&Window, With<PrimaryWindow>>, shot: &Option<Res<Target>>, images: &Assets<Image>) -> UVec2 {
    match shot {
        Some(t) => images.get(&t.0).map_or(UVec2::new(1600, 900), |i| i.size()),
        None => window.single().map_or(UVec2::new(1280, 720), |w| w.physical_size()),
    }
}

#[allow(clippy::too_many_arguments)]
fn switch(
    retro: Res<Retro>,
    mut on: Local<bool>,
    cam: Single<Entity, With<Camera3d>>,
    television: Query<Entity, With<Television>>,
    window: Query<&Window, With<PrimaryWindow>>,
    shot: Option<Res<Target>>,
    mut images: ResMut<Assets<Image>>,
    mut videos: ResMut<Assets<Video>>,
    mut commands: Commands,
) {
    if *on == retro.0 {
        return;
    }
    *on = retro.0;
    let screen = shot
        .as_ref()
        .map_or_else(RenderTarget::default, |t| RenderTarget::Image(t.0.clone().into()));
    let mut e = commands.entity(*cam);
    if !*on {
        e.insert((finish(), screen, Msaa::default(), ShadowFilteringMethod::default()));
        television.iter().for_each(|t| commands.entity(t).despawn());
        commands.remove_resource::<Picture>();
        commands.insert_resource(DirectionalLightShadowMap::default());
        return;
    }
    let size = outside(&window, &shot, &images);
    let picture = images.add(blank(size));
    // `Hdr` stays: Bevy's interface pass breaks if it is taken off a running camera.
    e.remove::<Bloom>().insert((
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        ShadowFilteringMethod::Hardware2x2,
        RenderTarget::Image(picture.clone().into()),
    ));
    let tv = commands
        .spawn((Television, Camera2d, Camera { order: 1, ..default() }, Msaa::Off, screen))
        .id();
    commands.spawn((
        Television,
        UiTargetCamera(tv),
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
        MaterialNode(videos.add(Video { picture: picture.clone() })),
    ));
    commands.insert_resource(Picture(picture));
    commands.insert_resource(DirectionalLightShadowMap { size: 512 });
}

/// Keep the picture the shape of the window.
fn fit(
    picture: Option<Res<Picture>>,
    window: Query<&Window, With<PrimaryWindow>>,
    shot: Option<Res<Target>>,
    mut images: ResMut<Assets<Image>>,
    mut videos: ResMut<Assets<Video>>,
) {
    let Some(picture) = picture else { return };
    let want = blank(outside(&window, &shot, &images));
    if images.get(&picture.0).is_some_and(|i| i.size() != want.size()) {
        let _ = images.insert(&picture.0, want);
        // The material holds on to the old picture until it is touched.
        videos.iter_mut().for_each(drop);
    }
}
