//! The skies a level can have, and the light they throw on metal and cloth.

use crate::level::part::Sky as Kind;
use crate::place::Places;
use crate::view::{Retro, grade};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{EnvironmentMapLight, GeneratedEnvironmentMapLight, NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{Material, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::view::ColorGrading;
use bevy::shader::ShaderRef;

/// Toward the sun you can see. The light on the stage comes from the same side but higher, so
/// shadows stay under the fighters.
const SUN: Vec3 = Vec3::new(0.62, 0.16, -0.77);
/// By day it is the sun that casts the shadows, wherever the level has put it. If it has none, it is here.
const DAY: Vec3 = Vec3::new(9.0, 14.0, 11.0);

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Sky>::default())
        .add_systems(Startup, setup)
        .add_systems(Update, (choose, reflect, tint))
        .add_systems(PostUpdate, follow.before(TransformSystems::Propagate));
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct Sky {
    #[uniform(0)]
    sun: Vec4,
}

impl Material for Sky {
    fn fragment_shader() -> ShaderRef {
        "shaders/sky.wesl".into()
    }
    fn specialize(
        _: &bevy::pbr::MaterialPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        _: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Dome(Kind);

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut skies: ResMut<Assets<Sky>>) {
    let ball = meshes.add(Sphere::new(600.0).mesh().uv(32, 16));
    for (which, sun, kind) in [(Kind::Storm, SUN, 0.0), (Kind::Day, DAY, 1.0)] {
        commands.spawn((
            Dome(which),
            Visibility::Hidden,
            Mesh3d(ball.clone()),
            MeshMaterial3d(skies.add(Sky {
                sun: sun.normalize().extend(kind),
            })),
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

fn follow(cam: Single<&Transform, (With<Camera3d>, Without<Dome>)>, mut domes: Query<&mut Transform, With<Dome>>) {
    for mut dome in &mut domes {
        dome.translation = cam.translation;
    }
}

/// The grade that suits the place. Retro mode has none.
fn tint(places: Res<Places>, retro: Res<Retro>, mut cam: Single<&mut ColorGrading, With<Camera3d>>, mut done: Local<Option<(Kind, bool)>>) {
    let now = (places.air().sky, retro.0);
    if *done != Some(now) {
        *done = Some(now);
        **cam = if retro.0 { ColorGrading::default() } else { grade(now.0) };
    }
}

fn choose(places: Res<Places>, mut domes: Query<(&Dome, &mut Visibility, &MeshMaterial3d<Sky>)>, mut skies: ResMut<Assets<Sky>>) {
    let air = places.air();
    for (d, mut v, m) in &mut domes {
        v.set_if_neq(if d.0 == air.sky {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if d.0 == Kind::Day && air.sky == Kind::Day {
            let want = places.sun().unwrap_or(DAY).normalize().extend(1.0);
            if skies.get(&m.0).is_some_and(|s| s.sun != want)
                && let Some(mut s) = skies.get_mut(&m.0)
            {
                s.sun = want;
            }
        }
    }
}

/// A plain copy of the shader's sky, good enough to light things by.
fn light(d: Vec3) -> Vec3 {
    let sun = SUN.normalize();
    let side = d.with_y(0.0).normalize_or(Vec3::X).dot(sun.with_y(0.0).normalize()).max(0.0);
    let s = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let up = d.y.max(0.0);
    let horizon = Vec3::new(0.16, 0.20, 0.33).lerp(Vec3::new(0.95, 0.42, 0.18), side.powi(5) * 0.9);
    let middle = Vec3::new(0.10, 0.15, 0.29).lerp(Vec3::new(0.32, 0.25, 0.30), side * 0.7);
    let mut c = horizon
        .lerp(middle, s(0.0, 0.26, up))
        .lerp(Vec3::new(0.05, 0.08, 0.2), s(0.16, 0.85, up));
    c += Vec3::new(1.0, 0.55, 0.28) * (d.dot(sun).max(0.0).powi(14) * 0.6 + d.dot(sun).max(0.0).powi(120) * 6.0);
    let cloud = Vec3::new(0.16, 0.17, 0.26).lerp(Vec3::new(0.5, 0.3, 0.22), side * 0.6);
    c.lerp(cloud, s(0.0, 0.13, -d.y))
}

/// The same for the day over the jungle, with the green ground throwing some of it back up.
fn day(d: Vec3, sun: Vec3) -> Vec3 {
    let s = d.dot(sun.normalize()).max(0.0);
    let up = d.y.max(0.0);
    let k = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut c = Vec3::new(0.30, 0.40, 0.44).lerp(Vec3::new(0.34, 0.48, 0.60), k(0.05, 0.75, up));
    c += Vec3::new(1.0, 0.74, 0.42) * (s.powi(6) * 0.25 + s.powi(60) * 1.5);
    // Walls and trees stand round the yard.
    c = c.lerp(Vec3::new(0.15, 0.17, 0.12), (1.0 - k(0.12, 0.38, d.y)) * 0.75);
    c.lerp(Vec3::new(0.115, 0.115, 0.055), k(0.0, 0.2, -d.y))
}

fn reflect(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cam: Single<Entity, With<Camera3d>>,
    places: Res<Places>,
    mut made: Local<Option<(bool, Vec3)>>,
) {
    // Indoors nothing of it is seen, so there it can stay as it was.
    let outside = match places.air().sky {
        Kind::Plain if made.is_some() => return,
        sky => sky == Kind::Day,
    };
    let sun = if outside { places.sun().unwrap_or(DAY) } else { SUN };
    if *made == Some((outside, sun)) {
        return;
    }
    *made = Some((outside, sun));
    const N: usize = 128;
    let mut data = Vec::with_capacity(N * N * 6 * 16);
    for face in 0..6 {
        for y in 0..N {
            for x in 0..N {
                let (u, v) = (((x as f32 + 0.5) / N as f32) * 2.0 - 1.0, ((y as f32 + 0.5) / N as f32) * 2.0 - 1.0);
                let d = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                // Cubemaps look along +Z, Bevy along -Z.
                let d = (d * Vec3::new(1.0, 1.0, -1.0)).normalize();
                let c = if outside { day(d, sun) } else { light(d) };
                for f in [c.x, c.y, c.z, 1.0] {
                    data.extend(f.to_le_bytes());
                }
            }
        }
    }
    let size = Extent3d {
        width: N as u32,
        height: N as u32,
        depth_or_array_layers: 6,
    };
    let mut image = Image::new(
        size,
        TextureDimension::D2,
        data,
        TextureFormat::Rgba32Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    // Bevy only works out a new one when the old one is gone.
    commands
        .entity(*cam)
        .remove::<EnvironmentMapLight>()
        .insert(GeneratedEnvironmentMapLight {
            environment_map: images.add(image),
            intensity: 0.0,
            ..default()
        });
}
