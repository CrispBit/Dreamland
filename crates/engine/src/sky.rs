//! The skies a level can have, and the light they throw on metal and cloth.

use crate::level::part::Sky as Kind;
use crate::place::{Place, Places};
use crate::view::{Retro, grade};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{EnvironmentMapLight, NotShadowCaster, NotShadowReceiver};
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

/// A light that has become part of the sky, kept for when its place is shown again.
#[cfg(all(target_arch = "wasm32", not(feature = "webgpu")))]
#[derive(Component, Clone)]
struct Baked(DirectionalLight);

fn reflect(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cam: Single<Entity, With<Camera3d>>,
    places: Res<Places>,
    mut made: Local<Option<(bool, Vec3, Place)>>,
    #[cfg(all(target_arch = "wasm32", not(feature = "webgpu")))] fills: Query<(
        Entity,
        AnyOf<(&DirectionalLight, &Baked)>,
        &Transform,
        AnyOf<(&Place, &ChildOf)>,
    )>,
    #[cfg(all(target_arch = "wasm32", not(feature = "webgpu")))] roots: Query<&Place>,
) {
    // Indoors nothing of it is seen, so there it can stay as it was.
    let outside = match places.air().sky {
        Kind::Plain if made.is_some() => return,
        sky => sky == Kind::Day,
    };
    let sun = if outside { places.sun().unwrap_or(DAY) } else { SUN };
    let here = places.here();
    if *made == Some((outside, sun, here)) {
        return;
    }
    *made = Some((outside, sun, here));
    // WebGL has one directional light and cannot work out a map from the sky, so there it is all
    // done here, with the lights that throw no shadow as part of the sky.
    #[cfg(all(target_arch = "wasm32", not(feature = "webgpu")))]
    {
        let mut lamps = Vec::new();
        for (e, (lit, baked), at, (own, inside)) in &fills {
            let place = own.or_else(|| roots.get(inside?.parent()).ok());
            let Some(l) = lit.or(baked.map(|b| &b.0)) else { continue };
            if l.shadow_maps_enabled || place != Some(&here) {
                continue;
            }
            let c = l.color.to_linear().to_vec3() * l.illuminance / places.air().reflections.max(1.0);
            lamps.push((*at.back(), c));
            if lit.is_some() {
                commands.entity(e).insert(Baked(l.clone())).remove::<DirectionalLight>();
            }
        }
        let map = baked::map(&mut images, |d| {
            let sky = if outside { day(d, sun) } else { light(d) };
            lamps.iter().fold(sky, |c, (to, l)| c + *l * baked::lobe(d.dot(*to)))
        });
        commands.entity(*cam).insert(map);
        return;
    }
    #[cfg(not(all(target_arch = "wasm32", not(feature = "webgpu"))))]
    commands
        .entity(*cam)
        .remove::<EnvironmentMapLight>()
        .insert(generated(&mut images, |d| if outside { day(d, sun) } else { light(d) }));
}

/// The direction a pixel of a cubemap looks in. Cubemaps look along +Z, Bevy along -Z.
fn looks(face: usize, x: usize, y: usize, n: usize) -> Vec3 {
    let (u, v) = (((x as f32 + 0.5) / n as f32) * 2.0 - 1.0, ((y as f32 + 0.5) / n as f32) * 2.0 - 1.0);
    let d = match face {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    };
    (d * Vec3::new(1.0, 1.0, -1.0)).normalize()
}

#[cfg(not(all(target_arch = "wasm32", not(feature = "webgpu"))))]
fn generated(images: &mut Assets<Image>, sky: impl Fn(Vec3) -> Vec3) -> bevy::light::GeneratedEnvironmentMapLight {
    const N: usize = 128;
    let mut data = Vec::with_capacity(N * N * 6 * 16);
    for face in 0..6 {
        for y in 0..N {
            for x in 0..N {
                let c = sky(looks(face, x, y, N));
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
    bevy::light::GeneratedEnvironmentMapLight {
        environment_map: images.add(image),
        intensity: 0.0,
        ..default()
    }
}

/// The light of the sky, worked out without the GPU.
#[cfg_attr(not(all(target_arch = "wasm32", not(feature = "webgpu"))), allow(dead_code))]
mod baked {
    use super::*;
    use std::f32::consts::TAU;

    /// How narrow a lamp in the sky is. Wide enough to be sampled well, and to look like a soft light.
    const NARROW: f32 = 24.0;

    /// How bright a lamp is, seen `cos` away from its middle. All of it together is 1.
    pub fn lobe(cos: f32) -> f32 {
        cos.max(0.0).powf(NARROW) * (NARROW + 1.0) / TAU
    }

    /// Half a float, for numbers from 0 up.
    pub fn half(x: f32) -> u16 {
        let x = x.clamp(0.0, 65504.0);
        if x < 6.2e-5 {
            return (x * 16_777_216.0) as u16;
        }
        (((x.to_bits() >> 13) as i32) - ((127 - 15) << 10)) as u16
    }

    /// Point `i` of `n`, spread evenly over a square.
    fn spread(i: u32, n: u32) -> (f32, f32) {
        ((i as f32 + 0.5) / n as f32, i.reverse_bits() as f32 / 4_294_967_296.0)
    }

    /// What comes from all around `n`, the more the closer.
    pub fn soft(n: Vec3, sky: &impl Fn(Vec3) -> Vec3) -> Vec3 {
        const MANY: u32 = 512;
        let (a, b) = n.any_orthonormal_pair();
        (0..MANY).fold(Vec3::ZERO, |sum, i| {
            let (u, v) = spread(i, MANY);
            let (s, c) = (TAU * v).sin_cos();
            sum + sky((a * c + b * s) * u.sqrt() + n * (1.0 - u).sqrt())
        }) / MANY as f32
    }

    /// What a surface this rough mirrors, looked at from straight above.
    pub fn rough(n: Vec3, roughness: f32, sky: &impl Fn(Vec3) -> Vec3) -> Vec3 {
        const MANY: u32 = 96;
        let a2 = roughness.powi(4);
        let (a, b) = n.any_orthonormal_pair();
        let (mut sum, mut all) = (Vec3::ZERO, 0.0);
        for i in 0..MANY {
            let (u, v) = spread(i, MANY);
            let cos = ((1.0 - u) / (1.0 + (a2 - 1.0) * u)).sqrt();
            let (s, c) = (TAU * v).sin_cos();
            let h = (a * c + b * s) * (1.0 - cos * cos).max(0.0).sqrt() + n * cos;
            let l = h * (2.0 * cos) - n;
            let w = l.dot(n);
            if w > 0.0 {
                sum += sky(l.normalize()) * w;
                all += w;
            }
        }
        sum / f32::max(all, 1e-6)
    }

    fn cube(images: &mut Assets<Image>, n: usize, mips: u32, at: impl Fn(Vec3, u32) -> Vec3) -> Handle<Image> {
        let mut data = Vec::new();
        for face in 0..6 {
            for mip in 0..mips {
                let n = n >> mip;
                for (y, x) in (0..n).flat_map(|y| (0..n).map(move |x| (y, x))) {
                    let c = at(looks(face, x, y, n), mip);
                    for f in [c.x, c.y, c.z, 1.0] {
                        data.extend(half(f).to_le_bytes());
                    }
                }
            }
        }
        let size = Extent3d {
            width: n as u32,
            height: n as u32,
            depth_or_array_layers: 6,
        };
        let mut image = Image::new_uninit(
            size,
            TextureDimension::D2,
            TextureFormat::Rgba16Float,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = mips;
        image.sampler = bevy::image::ImageSampler::linear();
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        images.add(image)
    }

    pub fn map(images: &mut Assets<Image>, sky: impl Fn(Vec3) -> Vec3) -> EnvironmentMapLight {
        const N: usize = 64;
        let mips = N.ilog2() + 1;
        EnvironmentMapLight {
            diffuse_map: cube(images, 8, 1, |d, _| soft(d, &sky)),
            specular_map: cube(images, N, mips, |d, mip| match mip {
                0 => sky(d),
                _ => rough(d, mip as f32 / (mips - 1) as f32, &sky),
            }),
            intensity: 0.0,
            ..default()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn light_is_neither_lost_nor_made() {
            for d in [Vec3::Y, Vec3::X, Vec3::new(1.0, -2.0, 0.5).normalize()] {
                assert!((soft(d, &|_| Vec3::ONE) - Vec3::ONE).length() < 1e-3);
                assert!((rough(d, 0.5, &|_| Vec3::ONE) - Vec3::ONE).length() < 1e-3);
            }
            // A lamp straight above gives a white floor what the same directional light would.
            let lit = soft(Vec3::Y, &|d| Vec3::splat(lobe(d.y))).x * std::f32::consts::PI;
            assert!((lit - 1.0).abs() < 0.06, "{lit}");
        }

        #[test]
        fn halves() {
            for (x, h) in [
                (0.0, 0),
                (1.0, 0x3C00),
                (0.5, 0x3800),
                (6.0, 0x4600),
                (65504.0, 0x7BFF),
                (1e9, 0x7BFF),
            ] {
                assert_eq!(half(x), h, "{x}");
            }
        }
    }
}
