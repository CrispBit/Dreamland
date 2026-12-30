//! Every effect is a flat piece of the sheet, and all of them go into two meshes that are rebuilt
//! each frame: one that adds light, one that covers what is behind it.

use super::sheet::{self, Cell};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.init_resource::<Batch>()
        .add_systems(Startup, setup)
        .add_systems(PostUpdate, upload.before(bevy::asset::AssetEventSystems));
}

#[derive(Default, Clone)]
struct Quad {
    at: [Vec3; 4],
    uv: [Vec2; 4],
    color: [LinearRgba; 4],
}

#[derive(Resource, Default)]
pub struct Batch {
    light: Vec<Quad>,
    cover: Vec<Quad>,
    pub eye: Vec3,
    right: Vec3,
    up: Vec3,
}

#[derive(Component, Clone, Copy)]
pub struct Layer(bool);

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let sheet = images.add(sheet::draw());
    for light in [false, true] {
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        commands.spawn((
            Layer(light),
            crate::late::Late,
            Mesh3d(meshes.add(fill(mesh, &[]))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color_texture: Some(sheet.clone()),
                alpha_mode: if light { AlphaMode::Add } else { AlphaMode::Blend },
                unlit: true,
                fog_enabled: false,
                cull_mode: None,
                double_sided: true,
                // Light is drawn over smoke.
                depth_bias: if light { 10.0 } else { 0.0 },
                ..default()
            })),
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

fn fill(mut mesh: Mesh, quads: &[Quad]) -> Mesh {
    // An empty mesh cannot be drawn, so there is always one with no size.
    let none = [Quad::default()];
    let quads = if quads.is_empty() { &none[..] } else { quads };
    let each = |f: &dyn Fn(&Quad, usize) -> [f32; 4]| quads.iter().flat_map(|q| (0..4).map(move |i| f(q, i))).collect::<Vec<_>>();
    let at: Vec<[f32; 3]> = quads.iter().flat_map(|q| q.at.map(|p| p.to_array())).collect();
    let uv: Vec<[f32; 2]> = quads.iter().flat_map(|q| q.uv.map(|p| p.to_array())).collect();
    let color = each(&|q, i| q.color[i].to_f32_array());
    let normal = vec![[0.0f32, 1.0, 0.0]; at.len()];
    let index = (0..quads.len() as u32)
        .flat_map(|i| [0, 1, 2, 2, 1, 3].map(|k| i * 4 + k))
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, at);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normal);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, color);
    mesh.insert_indices(Indices::U32(index));
    mesh
}

pub fn upload(mut b: ResMut<Batch>, q: Query<(&Layer, &Mesh3d)>, mut meshes: ResMut<Assets<Mesh>>, mut was: Local<[bool; 2]>) {
    let eye = b.eye;
    b.cover.sort_by(|x, y| {
        (y.at[0] + y.at[3])
            .distance(eye * 2.0)
            .total_cmp(&(x.at[0] + x.at[3]).distance(eye * 2.0))
    });
    for (layer, mesh) in &q {
        let quads = if layer.0 { &b.light } else { &b.cover };
        let had = std::mem::replace(&mut was[layer.0 as usize], !quads.is_empty());
        if (had || !quads.is_empty())
            && let Some(mut m) = meshes.get_mut(&mesh.0)
        {
            let old = std::mem::replace(&mut *m, Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()));
            *m = fill(old, quads);
        }
    }
    b.light.clear();
    b.cover.clear();
}

impl Batch {
    pub fn look_from(&mut self, cam: &Transform) {
        (self.eye, self.right, self.up) = (cam.translation, *cam.right(), *cam.up());
    }

    fn add(&mut self, cell: Cell, at: [Vec3; 4], color: [LinearRgba; 4], covers: bool) {
        let (o, s) = cell.uv();
        let uv = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|c| o + c * s);
        let list = if covers { &mut self.cover } else { &mut self.light };
        list.push(Quad { at, uv, color });
    }

    /// Faces the camera. `toward` pulls it that far toward the camera, clear of whatever was hit.
    pub fn sprite(&mut self, cell: Cell, at: Vec3, size: f32, roll: f32, color: LinearRgba, toward: f32) {
        // Nearer, and smaller to match, so it looks the same but is not cut by the floor.
        let far = (self.eye - at).length().max(0.1);
        let toward = toward.min(far * 0.5);
        let at = at + (self.eye - at) / far * toward;
        let size = size * (far - toward) / far;
        let (s, c) = roll.sin_cos();
        let (r, u) = ((self.right * c + self.up * s) * size, (self.up * c - self.right * s) * size);
        self.add(cell, [at - r + u, at + r + u, at - r - u, at + r - u], [color; 4], false);
    }

    pub fn smoke(&mut self, cell: Cell, at: Vec3, size: f32, roll: f32, color: LinearRgba) {
        let (s, c) = roll.sin_cos();
        let (r, u) = ((self.right * c + self.up * s) * size, (self.up * c - self.right * s) * size);
        self.add(cell, [at - r + u, at + r + u, at - r - u, at + r - u], [color; 4], true);
    }

    pub fn shadow(&mut self, at: Vec3, right: Vec3, ahead: Vec3, opacity: f32) {
        let shade = LinearRgba::new(0.008, 0.006, 0.018, opacity);
        self.add(
            Cell::Glow,
            [at - right + ahead, at + right + ahead, at - right - ahead, at + right - ahead],
            [shade; 4],
            true,
        );
    }

    /// Lies across `normal`.
    pub fn flat(&mut self, cell: Cell, at: Vec3, normal: Vec3, size: f32, roll: f32, color: LinearRgba) {
        let turn = Quat::from_rotation_arc(Vec3::Y, normal.normalize_or(Vec3::Y)) * Quat::from_rotation_y(roll);
        let (r, u) = (turn * Vec3::X * size, turn * Vec3::Z * size);
        self.add(cell, [at - r + u, at + r + u, at - r - u, at + r - u], [color; 4], false);
    }

    /// From a to b, turned to face the camera.
    pub fn streak(&mut self, cell: Cell, a: Vec3, b: Vec3, wide: f32, ca: LinearRgba, cb: LinearRgba) {
        let side = (b - a).cross(self.eye - (a + b) * 0.5).normalize_or_zero() * wide;
        self.add(cell, [a + side, b + side, a - side, b - side], [ca, cb, ca, cb], false);
    }

    /// A ribbon through points of (place, half width, colour), turned to face the camera.
    pub fn ribbon(&mut self, points: &[(Vec3, f32, LinearRgba)]) {
        let n = points.len();
        let side = |i: usize| {
            let d = points[(i + 1).min(n - 1)].0 - points[i.saturating_sub(1)].0;
            d.cross(self.eye - points[i].0).normalize_or_zero() * points[i].1
        };
        let sides: Vec<Vec3> = (0..n).map(side).collect();
        for i in 1..n {
            let ((a, _, ca), (b, _, cb)) = (points[i - 1], points[i]);
            let (sa, sb) = (sides[i - 1], sides[i]);
            self.add(Cell::Beam, [a + sa, b + sb, a - sa, b - sb], [ca, cb, ca, cb], false);
        }
    }

    /// The sheet a limb sweeps out: (tip, root, colour) from oldest to newest.
    pub fn swoosh(&mut self, points: &[(Vec3, Vec3, LinearRgba)]) {
        for w in points.windows(2) {
            let ((a, ra, ca), (b, rb, cb)) = (w[0], w[1]);
            self.add(Cell::Swoosh, [a, b, ra, rb], [ca, cb, ca, cb], false);
        }
    }
}
