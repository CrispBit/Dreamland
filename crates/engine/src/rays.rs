//! Light traced with rays, on graphics cards that are made for it: light that comes back from walls and floors in
//! their colours, shade where it cannot get to, and mirrored things that are not in the picture.
//!
//! Bevy's own (`bevy_solari`) only knows materials of one kind and nobody with bones, so this keeps its own copy of
//! the level on the card: all corners in one long list, one tree to search for each mesh, and one of all things
//! where they are now. Whoever has bones is put in place anew for every picture.
//!
//! `rays.wesl` follows one or two rays for every fourth point, `rays_clean.wesl` makes a picture out of that, and
//! `toon.wesl` adds it to the light. It gets there in the place of Bevy's ambient occlusion, which this does the work
//! of: a picture twice as high, and with a second size, by which the shader knows that it is ours.

use crate::level::part::Sky;
use crate::place::Places;
use crate::toon::{Soil, Toon};
use bevy::asset::{AssetEvent, UntypedAssetId};
use bevy::camera::{Exposure, MainPassResolutionOverride};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::light::{EnvironmentMapLight, NotShadowCaster};
use bevy::math::{Affine3A, Mat4};
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues as Values};
use bevy::pbr::{
    ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionResources, SkinUniforms, SsaoBindGroups, SsaoPipelineId,
    prepare_mesh_view_bind_groups,
};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_world::{MainEntity, RenderEntity};
use bevy::render::texture::{CachedTexture, FallbackImage, GpuImage};
use bevy::render::view::{ExtractedView, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bytemuck::{Pod, Zeroable};
use std::num::NonZeroU32;

/// On the camera: light its picture this way.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Rays {
    /// Something this far away takes no light from the surroundings any more, in metres.
    pub reach: f32,
    /// How much of the light a level has from everywhere is really from outside. The rest was made up for what rays
    /// find by themselves.
    pub share: f32,
}

impl Default for Rays {
    fn default() -> Self {
        Self { reach: 2.0, share: 0.4 }
    }
}

fn suit(places: Res<Places>, mut cam: Query<&mut Rays>) {
    let air = places.air();
    let want = Rays {
        reach: if air.sky == Sky::Plain { 2.0 } else { 4.0 },
        share: air.ray_fill(),
    };
    cam.iter_mut().for_each(|mut r| {
        r.set_if_neq(want);
    });
}

/// The most pictures that can be on things at once.
const PICTURES: NonZeroU32 = NonZeroU32::new(256).unwrap();
const LAMPS: usize = 32;

const NEEDS: WgpuFeatures = WgpuFeatures::EXPERIMENTAL_RAY_QUERY
    .union(WgpuFeatures::TEXTURE_BINDING_ARRAY)
    .union(WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING)
    .union(WgpuFeatures::PARTIALLY_BOUND_BINDING_ARRAY);

/// Whether a graphics card can do it.
pub fn able(device: &RenderDevice) -> bool {
    device.features().contains(NEEDS)
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, suit);
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    let on = resource_exists::<Pipes>;
    render
        .init_resource::<Scene>()
        .init_resource::<Store>()
        .add_systems(RenderStartup, setup)
        .add_systems(ExtractSchedule, gather.run_if(on))
        .add_systems(
            Render,
            (
                build.in_set(RenderSystems::PrepareResources),
                (lend, prepare_mesh_view_bind_groups, take_back)
                    .chain()
                    .run_if(|store: Res<Store>| store.now.is_some())
                    .after(RenderSystems::Prepare)
                    .before(RenderSystems::Render),
            )
                .run_if(on),
        )
        .add_systems(
            Core3d,
            trace.run_if(on).after(Core3dSystems::Prepass).before(Core3dSystems::MainPass),
        );
}

/// A corner of a triangle. The same in `rays.wesl`.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vert {
    at: [f32; 3],
    normal: u32,
    uv: [f32; 2],
    color: u32,
    unused: u32,
}

const VERT: u64 = size_of::<Vert>() as u64;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Piece {
    verts: u32,
    index: u32,
    look: u32,
    moves: u32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Look {
    color: [f32; 4],
    glow: [f32; 3],
    picture: i32,
    glows: i32,
    cut: f32,
    ground: u32,
    unused: u32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Lamp {
    at: [f32; 3],
    range: f32,
    color: [f32; 3],
    shadow: f32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Job {
    from: u32,
    hangs: u32,
    to: u32,
    many: u32,
    bones: u32,
    unused: [u32; 7],
}

#[derive(ShaderType, Clone, Copy, Default)]
struct Air {
    ambient: Vec3,
    lamps: u32,
    sky: f32,
    frame: u32,
    reach: f32,
    before: u32,
    share: f32,
    was_clip_from_world: Mat4,
    was_world_from_clip: Mat4,
}

/// What a material looks like from far away.
#[derive(Clone)]
struct Seen {
    color: Vec4,
    glow: Vec3,
    /// How much of the glow the camera's exposure goes for.
    exposed: f32,
    picture: Option<AssetId<Image>>,
    glows: Option<AssetId<Image>>,
    cut: Option<f32>,
    ground: bool,
}

impl Seen {
    fn of(m: &StandardMaterial) -> Self {
        Self {
            color: m.base_color.to_linear().to_vec4(),
            glow: m.emissive.to_vec3(),
            exposed: m.emissive_exposure_weight,
            picture: m.base_color_texture.as_ref().map(|h| h.id()),
            glows: m.emissive_texture.as_ref().map(|h| h.id()),
            cut: if let AlphaMode::Mask(c) = m.alpha_mode { Some(c) } else { None },
            ground: false,
        }
    }
}

struct Thing {
    entity: MainEntity,
    mesh: AssetId<Mesh>,
    look: u32,
    at: Affine3A,
    bones: bool,
}

/// What there is, from the game's side.
#[derive(Resource, Default)]
struct Scene {
    things: Vec<Thing>,
    looks: Vec<Seen>,
    lamps: Vec<Lamp>,
    ambient: Vec3,
    /// How bright the sky is, and its picture.
    sky: f32,
    dome: Option<AssetId<Image>>,
    /// Meshes seen for the first time.
    fresh: Vec<(AssetId<Mesh>, Option<Shape>)>,
    gone: Vec<AssetId<Mesh>>,
    known: HashSet<AssetId<Mesh>>,
    /// The camera this is for, and how it wants it.
    view: Option<(Entity, Rays)>,
}

struct Shape {
    verts: Vec<Vert>,
    index: Vec<u32>,
    /// Bones and weights.
    hang: Vec<[u32; 4]>,
}

/// Two numbers from -1 to 1 for a direction.
fn fold(n: Vec3) -> u32 {
    let n = n.normalize_or(Vec3::Y);
    let p = n.truncate() / (n.x.abs() + n.y.abs() + n.z.abs());
    let p = if n.z >= 0.0 {
        p
    } else {
        let s = |x: f32| if x >= 0.0 { 1.0 } else { -1.0 };
        Vec2::new((1.0 - p.y.abs()) * s(p.x), (1.0 - p.x.abs()) * s(p.y))
    };
    let half = |x: f32| (x * 32767.0).round() as i16 as u16 as u32;
    half(p.x) | half(p.y) << 16
}

impl Shape {
    fn of(m: &Mesh) -> Option<Self> {
        if m.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let Values::Float32x3(at) = m.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else {
            return None;
        };
        let Values::Float32x3(normal) = m.try_attribute(Mesh::ATTRIBUTE_NORMAL).ok()? else {
            return None;
        };
        let uv = match m.try_attribute(Mesh::ATTRIBUTE_UV_0) {
            Ok(Values::Float32x2(v)) => Some(v),
            _ => None,
        };
        let color = |i: usize| match m.try_attribute(Mesh::ATTRIBUTE_COLOR) {
            Ok(Values::Float32x4(v)) => v[i].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8),
            Ok(Values::Unorm8x4(v)) => v[i],
            Ok(Values::Unorm16x4(v)) => v[i].map(|x| (x >> 8) as u8),
            _ => [255; 4],
        };
        let verts: Vec<_> = (0..at.len())
            .map(|i| Vert {
                at: at[i],
                normal: fold(normal[i].into()),
                uv: uv.map_or([0.0; 2], |v| v[i]),
                color: u32::from_le_bytes(color(i)),
                unused: 0,
            })
            .collect();
        let index = match m.try_indices().ok() {
            Some(Indices::U16(v)) => v.iter().map(|i| *i as u32).collect(),
            Some(Indices::U32(v)) => v.clone(),
            None => (0..at.len() as u32).collect(),
        };
        let hang = match (
            m.try_attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
            m.try_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
        ) {
            (Ok(Values::Uint16x4(j)), Ok(Values::Float32x4(w))) => j
                .iter()
                .zip(w)
                .map(|(j, w)| {
                    let sum = w.iter().sum::<f32>().max(1e-6);
                    let w = w.map(|w| (w / sum * 65535.0).round() as u32);
                    let two = |a: u32, b: u32| a | b << 16;
                    [
                        two(j[0] as u32, j[1] as u32),
                        two(j[2] as u32, j[3] as u32),
                        two(w[0], w[1]),
                        two(w[2], w[3]),
                    ]
                })
                .collect(),
            _ => vec![],
        };
        (!index.is_empty()).then_some(Self { verts, index, hang })
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn gather(
    mut scene: ResMut<Scene>,
    cam: Extract<Query<(RenderEntity, &Rays, Option<&EnvironmentMapLight>)>>,
    things: Extract<
        Query<
            (
                Entity,
                &Mesh3d,
                AnyOf<(&MeshMaterial3d<Toon>, &MeshMaterial3d<Soil>, &MeshMaterial3d<StandardMaterial>)>,
                &GlobalTransform,
                &InheritedVisibility,
                Has<SkinnedMesh>,
            ),
            Without<NotShadowCaster>,
        >,
    >,
    suns: Extract<Query<(&DirectionalLight, &GlobalTransform, &InheritedVisibility)>>,
    points: Extract<Query<(&PointLight, &GlobalTransform, &InheritedVisibility)>>,
    ambient: Extract<Res<GlobalAmbientLight>>,
    meshes: Extract<Res<Assets<Mesh>>>,
    toons: Extract<Res<Assets<Toon>>>,
    plain: Extract<Res<Assets<StandardMaterial>>>,
    mut changes: Extract<MessageReader<AssetEvent<Mesh>>>,
) {
    let scene = &mut *scene;
    for e in changes.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = e
            && scene.known.remove(id)
        {
            scene.gone.push(*id);
        }
    }
    scene.things.clear();
    scene.looks.clear();
    scene.lamps.clear();
    let Ok((view, rays, sky)) = cam.single() else {
        scene.view = None;
        return;
    };
    scene.view = Some((view, *rays));
    (scene.sky, scene.dome) = sky.map_or((0.0, None), |s| (s.intensity, Some(s.specular_map.id())));
    scene.ambient = ambient.color.to_linear().to_vec3() * ambient.brightness;

    let mut looks: HashMap<UntypedAssetId, Option<u32>> = HashMap::default();
    for (entity, mesh, (toon, soil, own), at, shown, bones) in &things {
        if !shown.get() {
            continue;
        }
        let id = match (toon, soil, own) {
            (Some(m), ..) => m.0.id().untyped(),
            (_, Some(m), _) => m.0.id().untyped(),
            (.., Some(m)) => m.0.id().untyped(),
            _ => continue,
        };
        let look = *looks.entry(id).or_insert_with(|| {
            let seen = match (toon, soil, own) {
                (Some(m), ..) => {
                    let t = toons.get(&m.0)?;
                    // Somebody who is fading away.
                    if t.extension.params.style.z > 0.5 {
                        return None;
                    }
                    Seen::of(&t.base)
                }
                (_, Some(_), _) => Seen {
                    ground: true,
                    ..Seen::of(&StandardMaterial::default())
                },
                (.., Some(m)) => Seen::of(
                    plain
                        .get(&m.0)
                        .filter(|m| matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)))?,
                ),
                _ => return None,
            };
            scene.looks.push(seen);
            Some(scene.looks.len() as u32 - 1)
        });
        let Some(look) = look else { continue };
        let mesh = mesh.0.id();
        if !scene.known.contains(&mesh) {
            let Some(m) = meshes.get(mesh) else { continue };
            scene.known.insert(mesh);
            scene.fresh.push((mesh, Shape::of(m)));
        }
        scene.things.push(Thing {
            entity: entity.into(),
            mesh,
            look,
            at: at.affine(),
            bones,
        });
    }
    for (l, at, shown) in &suns {
        if shown.get() && l.illuminance > 0.0 {
            scene.lamps.push(Lamp {
                at: at.back().to_array(),
                range: 0.0,
                color: (l.color.to_linear().to_vec3() * l.illuminance).to_array(),
                shadow: l.shadow_maps_enabled as u32 as f32,
            });
        }
    }
    for (l, at, shown) in &points {
        if shown.get() && l.intensity > 0.0 {
            scene.lamps.push(Lamp {
                at: at.translation().to_array(),
                range: l.range,
                color: (l.color.to_linear().to_vec3() * l.intensity / (4.0 * std::f32::consts::PI)).to_array(),
                shadow: 1.0,
            });
        }
    }
    scene.lamps.truncate(LAMPS);
}

/// One mesh in the long lists.
struct Kept {
    verts: u32,
    index: u32,
    many: u32,
    corners: u32,
    /// Where its bones are written down, if it has any.
    hang: Option<u32>,
    /// The tree to search, and what it was made for. Whoever has bones has one of their own.
    tree: Option<(Blas, BlasTriangleGeometrySizeDescriptor)>,
}

/// Somebody with bones.
struct Body {
    tree: Blas,
    mesh: AssetId<Mesh>,
    size: BlasTriangleGeometrySizeDescriptor,
    /// Where the corners go.
    to: u32,
    seen: bool,
}

/// Everything on the graphics card.
#[derive(Resource, Default)]
struct Store {
    verts: Vec<Vert>,
    index: Vec<u32>,
    hang: Vec<[u32; 4]>,
    kept: HashMap<AssetId<Mesh>, Option<Kept>>,
    bodies: HashMap<(MainEntity, AssetId<Mesh>), Body>,
    /// Corners in the lists that belong to nothing any more.
    lost: usize,
    still: Option<Buffer>,
    indices: Option<Buffer>,
    hangs: Option<Buffer>,
    moving: Option<Buffer>,
    /// Meshes whose tree is still to be made.
    bare: Vec<AssetId<Mesh>>,
    tree: Option<(Tlas, u32)>,
    pictures: Option<Pictures>,
    /// For this picture, and nothing if there is none to make.
    now: Option<Now>,
    frame: u32,
    last: Option<Mat4>,
}

/// What it is drawn into, which has to last from one picture to the next.
struct Pictures {
    size: UVec2,
    raw: [TextureView; 3],
    /// All that is in it so far: light from all round, what is mirrored, and which surface it is.
    sum: [[TextureView; 3]; 2],
    /// Two to go back and forth between.
    work: [[TextureView; 2]; 2],
    /// What the materials read.
    out: CachedTexture,
    onto: TextureView,
}

struct Now {
    view: Entity,
    scene: BindGroup,
    air: Buffer,
    jobs: Vec<(BindGroup, u32)>,
    size: UVec2,
}

#[derive(Resource)]
struct Pipes {
    scene: BindGroupLayoutDescriptor,
    views: BindGroupLayoutDescriptor,
    raw: BindGroupLayoutDescriptor,
    clean: BindGroupLayoutDescriptor,
    skin: BindGroupLayoutDescriptor,
    trace: CachedComputePipelineId,
    blend: CachedComputePipelineId,
    smooth: CachedComputePipelineId,
    enlarge: CachedComputePipelineId,
    skinning: CachedComputePipelineId,
    sampler: Sampler,
    steps: [Buffer; 4],
}

fn setup(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    if !able(&device) {
        return;
    }
    let list = || storage_buffer_read_only_sized(false, None);
    let picture = || texture_2d(TextureSampleType::Float { filterable: false });
    let number = || texture_2d(TextureSampleType::Uint);
    let out = |f| texture_storage_2d(f, StorageTextureAccess::WriteOnly);
    let (light, shape) = (TextureFormat::Rgba16Float, TextureFormat::Rgba32Uint);
    let layout = |name: &'static str, entries: &[BindGroupLayoutEntry]| BindGroupLayoutDescriptor::new(name, entries);
    let scene = layout(
        "rays_scene",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                acceleration_structure(),
                list(),
                list(),
                list(),
                list(),
                list(),
                list(),
                texture_2d(TextureSampleType::Float { filterable: true }).count(PICTURES),
                sampler(SamplerBindingType::Filtering),
                texture_cube(TextureSampleType::Float { filterable: true }),
            ),
        ),
    );
    let views = layout(
        "rays_view",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<Air>(false),
                texture_depth_2d(),
                picture(),
                picture(),
            ),
        ),
    );
    let raw = layout(
        "rays_raw",
        &BindGroupLayoutEntries::sequential(ShaderStages::COMPUTE, (out(light), out(light), out(shape))),
    );
    let clean = layout(
        "rays_clean",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                picture(),
                picture(),
                number(),
                picture(),
                picture(),
                number(),
                out(light),
                out(light),
                out(shape),
                uniform_buffer_sized(false, None),
            ),
        ),
    );
    let skin = layout(
        "rays_skin",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                list(),
                list(),
                list(),
                storage_buffer_sized(false, None),
                uniform_buffer_sized(false, None),
            ),
        ),
    );
    let pipe = |file: &str, name: &'static str, layout: Vec<BindGroupLayoutDescriptor>| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("rays_{name}").into()),
            layout,
            shader: assets.load(format!("shaders/{file}.wesl")),
            entry_point: Some(name.into()),
            ..default()
        })
    };
    let empty = layout("rays_nothing", &[]);
    let cleaning = || vec![empty.clone(), views.clone(), clean.clone()];
    commands.insert_resource(Pipes {
        trace: pipe("rays", "trace", vec![scene.clone(), views.clone(), raw.clone()]),
        blend: pipe("rays_clean", "blend", cleaning()),
        smooth: pipe("rays_clean", "smooth_out", cleaning()),
        enlarge: pipe("rays_clean", "enlarge", cleaning()),
        skinning: pipe("rays_skin", "skin", vec![skin.clone()]),
        sampler: device.create_sampler(&SamplerDescriptor {
            label: Some("rays"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..default()
        }),
        steps: [1i32, 2, 4, 8].map(|wide| {
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("rays_step"),
                contents: bytemuck::cast_slice(&[wide, 0, 0, 0]),
                usage: BufferUsages::UNIFORM,
            })
        }),
        scene,
        views,
        raw,
        clean,
        skin,
    });
}

fn buffer(device: &RenderDevice, name: &str, bytes: &[u8], usage: BufferUsages) -> Buffer {
    // There is always something in it, or it could not be bound.
    let nothing = [0u8; 64];
    device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some(name),
        contents: if bytes.is_empty() { &nothing } else { bytes },
        usage: usage | BufferUsages::STORAGE,
    })
}

fn sized(corners: u32, many: u32, solid: bool) -> BlasTriangleGeometrySizeDescriptor {
    BlasTriangleGeometrySizeDescriptor {
        vertex_format: VertexFormat::Float32x3,
        vertex_count: corners,
        index_format: Some(IndexFormat::Uint32),
        index_count: Some(many),
        flags: if solid {
            AccelerationStructureGeometryFlags::OPAQUE
        } else {
            AccelerationStructureGeometryFlags::empty()
        },
    }
}

impl Store {
    /// Take in meshes that are new, and forget those that are gone.
    fn sort(&mut self, scene: &mut Scene, device: &RenderDevice) {
        for id in scene.gone.drain(..) {
            if let Some(Some(k)) = self.kept.remove(&id) {
                self.lost += k.corners as usize;
            }
        }
        // More than half of it is of no use: start over, with what the next picture needs.
        if self.lost > 200_000.max(self.verts.len() / 2) {
            *self = Self {
                pictures: self.pictures.take(),
                frame: self.frame,
                last: self.last,
                ..default()
            };
            scene.known.clear();
            scene.fresh.clear();
            scene.things.clear();
            return;
        }
        if scene.fresh.is_empty() {
            return;
        }
        for (id, shape) in scene.fresh.drain(..) {
            let kept = shape.map(|s| {
                let kept = Kept {
                    verts: self.verts.len() as u32,
                    index: self.index.len() as u32,
                    many: s.index.len() as u32,
                    corners: s.verts.len() as u32,
                    hang: (!s.hang.is_empty()).then_some(self.hang.len() as u32),
                    tree: None,
                };
                self.verts.extend(s.verts);
                self.index.extend(s.index);
                self.hang.extend(s.hang);
                if kept.hang.is_none() {
                    self.bare.push(id);
                }
                kept
            });
            self.kept.insert(id, kept);
        }
        let usage = BufferUsages::BLAS_INPUT;
        self.still = Some(buffer(device, "rays_still", bytemuck::cast_slice(&self.verts), usage));
        self.indices = Some(buffer(device, "rays_index", bytemuck::cast_slice(&self.index), usage));
        self.hangs = Some(buffer(device, "rays_hang", bytemuck::cast_slice(&self.hang), BufferUsages::empty()));
    }
}

#[allow(clippy::too_many_arguments)]
fn build(
    mut scene: ResMut<Scene>,
    mut store: ResMut<Store>,
    pipes: Res<Pipes>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    skins: Res<SkinUniforms>,
    images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    views: Query<(
        &ExtractedCamera,
        &ExtractedView,
        Option<&MainPassResolutionOverride>,
        Option<&Exposure>,
    )>,
) {
    let store = &mut *store;
    store.now = None;
    store.sort(&mut scene, &device);
    let Some((view, rays)) = scene.view else {
        store.last = None;
        return;
    };
    let Ok((camera, extracted, smaller, exposure)) = views.get(view) else {
        return;
    };
    let Some(whole) = camera.physical_viewport_size else { return };
    let size = smaller.map_or(whole, |s| s.0);
    if scene.things.is_empty() || store.still.is_none() {
        return;
    }
    let wgpu = device.wgpu_device();

    // Whether light goes through some of it, for each mesh.
    let holes: HashSet<_> = scene
        .things
        .iter()
        .filter(|t| scene.looks[t.look as usize].cut.is_some())
        .map(|t| t.mesh)
        .collect();
    for id in &store.bare {
        let Some(Some(k)) = store.kept.get_mut(id) else { continue };
        let size = sized(k.corners, k.many, !holes.contains(id));
        let tree = wgpu.create_blas(
            &CreateBlasDescriptor {
                label: Some("rays_mesh"),
                flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: AccelerationStructureUpdateMode::Build,
            },
            BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        k.tree = Some((tree, size));
    }

    // Where everything is.
    let mut pieces = Vec::with_capacity(scene.things.len());
    let mut jobs = vec![];
    let mut room = 0;
    store.bodies.values_mut().for_each(|b| b.seen = false);
    let most = (scene.things.len() as u32).next_power_of_two().max(1024);
    if store.tree.as_ref().is_none_or(|t| t.1 < most) {
        store.tree = Some((
            wgpu.create_tlas(&CreateTlasDescriptor {
                label: Some("rays_world"),
                flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: AccelerationStructureUpdateMode::Build,
                max_instances: most,
            }),
            most,
        ));
    }
    let (tree, most) = store.tree.as_mut().unwrap();
    for t in &scene.things {
        let Some(Some(k)) = store.kept.get(&t.mesh) else { continue };
        let mut piece = Piece {
            verts: k.verts,
            index: k.index,
            look: t.look,
            moves: 0,
        };
        let i = pieces.len();
        let (blas, at) = if let (true, Some(hang)) = (t.bones, k.hang) {
            let Some(bones) = skins.skin_index(t.entity) else { continue };
            let body = store.bodies.entry((t.entity, t.mesh)).or_insert_with(|| {
                let size = sized(k.corners, k.many, true);
                Body {
                    tree: wgpu.create_blas(
                        &CreateBlasDescriptor {
                            label: Some("rays_body"),
                            flags: AccelerationStructureFlags::PREFER_FAST_BUILD,
                            update_mode: AccelerationStructureUpdateMode::Build,
                        },
                        BlasGeometrySizeDescriptors::Triangles {
                            descriptors: vec![size.clone()],
                        },
                    ),
                    mesh: t.mesh,
                    size,
                    to: 0,
                    seen: true,
                }
            });
            (body.to, body.seen) = (room, true);
            jobs.push(Job {
                from: k.verts,
                hangs: hang,
                to: room,
                many: k.corners,
                bones,
                unused: [0; 7],
            });
            (piece.verts, piece.moves) = (room, 1);
            room += k.corners;
            (&body.tree, Affine3A::IDENTITY)
        } else {
            let Some((tree, _)) = &k.tree else { continue };
            (tree, t.at)
        };
        let (m, p) = (at.matrix3, at.translation);
        let row = |i: usize| [m.x_axis[i], m.y_axis[i], m.z_axis[i], p[i]];
        let rows: [f32; 12] = bytemuck::cast([row(0), row(1), row(2)]);
        tree[i] = Some(TlasInstance::new(blas, rows, i as u32, 0xFF));
        pieces.push(piece);
    }
    for i in pieces.len()..*most as usize {
        if tree[i].take().is_none() {
            break;
        }
    }
    store.bodies.retain(|_, b| b.seen);
    let need = room.max(1) as u64 * VERT;
    if store.moving.as_ref().is_none_or(|m| m.size() < need) {
        store.moving = Some(device.create_buffer(&BufferDescriptor {
            label: Some("rays_moving"),
            size: need * 5 / 4 / VERT * VERT + VERT,
            usage: BufferUsages::STORAGE | BufferUsages::BLAS_INPUT,
            mapped_at_creation: false,
        }));
    }

    // What everything looks like.
    let mut pictures = vec![];
    let mut places: HashMap<AssetId<Image>, i32> = HashMap::default();
    let mut picture = |id: Option<AssetId<Image>>| -> i32 {
        let Some(id) = id else { return -1 };
        *places.entry(id).or_insert_with(|| match images.get(id) {
            Some(i) if pictures.len() < PICTURES.get() as usize => {
                pictures.push(&*i.texture_view);
                pictures.len() as i32 - 1
            }
            _ => -1,
        })
    };
    let ev = exposure.map_or_else(|| Exposure::default().exposure(), Exposure::exposure);
    let looks: Vec<_> = scene
        .looks
        .iter()
        .map(|l| Look {
            color: l.color.to_array(),
            glow: (l.glow * (1.0 + (ev - 1.0) * l.exposed)).to_array(),
            picture: picture(l.picture),
            glows: picture(l.glows),
            cut: l.cut.unwrap_or(-1.0),
            ground: l.ground as u32,
            unused: 0,
        })
        .collect();
    if pictures.is_empty() {
        pictures.push(&*fallback.d2.texture_view);
    }

    let clip_from_world = extracted.clip_from_view * extracted.world_from_view.to_matrix().inverse();
    if store.pictures.as_ref().is_none_or(|p| p.size != size) {
        store.pictures = Some(Pictures::new(&device, size));
        store.last = None;
    }
    store.frame = store.frame.wrapping_add(1);
    let air = Air {
        ambient: scene.ambient,
        lamps: scene.lamps.len() as u32,
        sky: scene.sky,
        frame: store.frame,
        reach: rays.reach,
        before: store.last.is_some() as u32,
        share: rays.share,
        was_clip_from_world: store.last.unwrap_or(clip_from_world),
        was_world_from_clip: store.last.unwrap_or(clip_from_world).inverse(),
    };
    store.last = Some(clip_from_world);
    let mut air_buffer = UniformBuffer::from(air);
    air_buffer.write_buffer(&device, &queue);

    let (still, moving, index, hangs) = (
        store.still.as_ref().unwrap(),
        store.moving.as_ref().unwrap(),
        store.indices.as_ref().unwrap(),
        store.hangs.as_ref().unwrap(),
    );
    let dome = scene.dome.and_then(|d| images.get(d)).unwrap_or(&fallback.cube);
    let list = |name, bytes: &[u8]| buffer(&device, name, bytes, BufferUsages::empty());
    let group = device.create_bind_group(
        "rays_scene",
        &cache.get_bind_group_layout(&pipes.scene),
        &BindGroupEntries::sequential((
            tree.as_binding(),
            still.as_entire_binding(),
            moving.as_entire_binding(),
            index.as_entire_binding(),
            list("rays_pieces", bytemuck::cast_slice(&pieces)).as_entire_binding(),
            list("rays_looks", bytemuck::cast_slice(&looks)).as_entire_binding(),
            list("rays_lamps", bytemuck::cast_slice(&scene.lamps)).as_entire_binding(),
            pictures.as_slice(),
            &pipes.sampler,
            &dome.texture_view,
        )),
    );
    let jobs = jobs
        .iter()
        .map(|j| {
            let job = device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("rays_job"),
                contents: bytemuck::bytes_of(j),
                usage: BufferUsages::UNIFORM,
            });
            let group = device.create_bind_group(
                "rays_skin",
                &cache.get_bind_group_layout(&pipes.skin),
                &BindGroupEntries::sequential((
                    still.as_entire_binding(),
                    hangs.as_entire_binding(),
                    skins.current_buffer.as_entire_binding(),
                    moving.as_entire_binding(),
                    job.as_entire_binding(),
                )),
            );
            (group, j.many)
        })
        .collect();
    store.now = Some(Now {
        view,
        scene: group,
        air: air_buffer.buffer().unwrap().clone(),
        jobs,
        size,
    });
}

impl Pictures {
    fn new(device: &RenderDevice, size: UVec2) -> Self {
        let half = (size + 1) / 2;
        let make = |name, size: UVec2, format, levels| {
            device.create_texture(&TextureDescriptor {
                label: Some(name),
                size: Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
        };
        let light = || make("rays_light", half, TextureFormat::Rgba16Float, 1).create_view(&default());
        let shape = || make("rays_shape", half, TextureFormat::Rgba32Uint, 1).create_view(&default());
        let out = make("rays", UVec2::new(size.x, size.y * 2), TextureFormat::Rgba16Float, 2);
        Self {
            size,
            raw: [light(), light(), shape()],
            sum: [[light(), light(), shape()], [light(), light(), shape()]],
            work: [[light(), light()], [light(), light()]],
            onto: out.create_view(&TextureViewDescriptor {
                mip_level_count: Some(1),
                ..default()
            }),
            out: CachedTexture {
                default_view: out.create_view(&default()),
                texture: out,
            },
        }
    }
}

/// The materials read the rays through the ambient occlusion binding.
fn lend(store: Res<Store>, mut views: Query<&mut ScreenSpaceAmbientOcclusionResources>) {
    if let Ok(mut there) = views.get_mut(store.now.as_ref().unwrap().view) {
        there.screen_space_ambient_occlusion_texture = store.pictures.as_ref().unwrap().out.clone();
    }
}

/// The bind group keeps the texture. Bevy must never reuse it as an R16Float output, even on an inactive camera.
fn take_back(store: Res<Store>, mut commands: Commands) {
    commands.entity(store.now.as_ref().unwrap().view).remove::<(
        ScreenSpaceAmbientOcclusion,
        ScreenSpaceAmbientOcclusionResources,
        SsaoPipelineId,
        SsaoBindGroups,
    )>();
}

#[allow(clippy::too_many_arguments)]
fn trace(
    view: ViewQuery<(&ViewPrepassTextures, &ViewUniformOffset)>,
    uniforms: Res<ViewUniforms>,
    mut store: ResMut<Store>,
    pipes: Res<Pipes>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let entity = view.entity();
    let (prepass, offset) = view.into_inner();
    let store = &mut *store;
    let Some(now) = store.now.as_ref().filter(|n| n.view == entity) else {
        return;
    };
    let pipe = |id| cache.get_compute_pipeline(id);
    let (Some(tracing), Some(blend), Some(smooth), Some(enlarge), Some(skinning)) = (
        pipe(pipes.trace),
        pipe(pipes.blend),
        pipe(pipes.smooth),
        pipe(pipes.enlarge),
        pipe(pipes.skinning),
    ) else {
        store.last = None;
        return;
    };
    let (Some(depth), Some(normals), Some(motion), Some(uniforms)) = (
        prepass.depth_only_view(),
        prepass.normal_view(),
        prepass.motion_vectors_view(),
        uniforms.uniforms.binding(),
    ) else {
        return;
    };
    let pictures = store.pictures.as_ref().unwrap();
    let recorder = ctx.diagnostic_recorder();
    let recorder = recorder.as_deref();
    let encoder = ctx.command_encoder();

    // Everybody where they are now.
    let span = recorder.time_span(encoder, "rays_build");
    if !now.jobs.is_empty() {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("rays_skin"),
            ..default()
        });
        pass.set_pipeline(skinning);
        for (group, many) in &now.jobs {
            pass.set_bind_group(0, group, &[]);
            let groups = many.div_ceil(64);
            pass.dispatch_workgroups(groups.min(1024), groups.div_ceil(1024), 1);
        }
    }
    let (still, moving, index) = (
        store.still.as_ref().unwrap(),
        store.moving.as_ref().unwrap(),
        store.indices.as_ref().unwrap(),
    );
    let geometry = |size, vertices, first_vertex, first_index| {
        BlasGeometries::TriangleGeometries(vec![BlasTriangleGeometry {
            size,
            vertex_buffer: vertices,
            first_vertex,
            vertex_stride: VERT,
            index_buffer: Some(index),
            first_index: Some(first_index),
            transform_buffer: None,
            transform_buffer_offset: None,
        }])
    };
    let mut entries = vec![];
    for id in &store.bare {
        let Some(Some(k)) = store.kept.get(id) else { continue };
        let Some((tree, size)) = &k.tree else { continue };
        entries.push(BlasBuildEntry {
            blas: tree,
            geometry: geometry(size, still, k.verts, k.index),
        });
    }
    for b in store.bodies.values() {
        let Some(Some(k)) = store.kept.get(&b.mesh) else { continue };
        entries.push(BlasBuildEntry {
            blas: &b.tree,
            geometry: geometry(&b.size, moving, b.to, k.index),
        });
    }
    encoder.build_acceleration_structures(&entries, store.tree.as_ref().map(|t| &t.0));
    span.end(encoder);
    drop(entries);
    store.bare.clear();

    let layout = |l| cache.get_bind_group_layout(l);
    let views = device.create_bind_group(
        "rays_view",
        &layout(&pipes.views),
        &BindGroupEntries::sequential((uniforms, now.air.as_entire_binding(), depth, normals, motion)),
    );
    let raw = device.create_bind_group(
        "rays_raw",
        &layout(&pipes.raw),
        &BindGroupEntries::sequential((&pictures.raw[0], &pictures.raw[1], &pictures.raw[2])),
    );
    let (new, old) = if store.frame.is_multiple_of(2) { (0, 1) } else { (1, 0) };
    let (new, old) = (&pictures.sum[new], &pictures.sum[old]);
    let [one, two] = &pictures.work;
    let spare = &pictures.raw[2];
    let step = |i: usize| pipes.steps[i].as_entire_binding();
    let clean = |now: [&TextureView; 3], before: [&TextureView; 3], out: [&TextureView; 3], wide: usize| {
        device.create_bind_group(
            "rays_clean",
            &layout(&pipes.clean),
            &BindGroupEntries::sequential((
                now[0],
                now[1],
                now[2],
                before[0],
                before[1],
                before[2],
                out[0],
                out[1],
                out[2],
                step(wide),
            )),
        )
    };
    let was = [&old[0], &old[1], &old[2]];
    let shape = &new[2];
    let blended = clean(
        [&pictures.raw[0], &pictures.raw[1], &pictures.raw[2]],
        was,
        [&new[0], &new[1], &new[2]],
        0,
    );
    let smoothed = [
        clean([&new[0], &new[1], shape], was, [&one[0], &one[1], spare], 0),
        clean([&one[0], &one[1], shape], was, [&two[0], &two[1], spare], 1),
        clean([&two[0], &two[1], shape], was, [&one[0], &one[1], spare], 2),
        clean([&one[0], &one[1], shape], was, [&two[0], &two[1], spare], 3),
    ];
    let larger = clean([&two[0], &two[1], shape], was, [&pictures.onto, &one[1], spare], 0);

    let half = ((now.size + 1) / 2 + 7) / 8;
    let whole = (now.size + 7) / 8;
    let span = recorder.time_span(encoder, "rays_trace");
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("rays_trace"),
            ..default()
        });
        pass.set_pipeline(tracing);
        pass.set_bind_group(0, &now.scene, &[]);
        pass.set_bind_group(1, &views, &[offset.offset]);
        pass.set_bind_group(2, &raw, &[]);
        pass.dispatch_workgroups(half.x, half.y, 1);
    }
    span.end(encoder);
    let span = recorder.time_span(encoder, "rays_clean");
    {
        let nothing = device.create_bind_group("rays_nothing", &layout(&BindGroupLayoutDescriptor::new("rays_nothing", &[])), &[]);
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("rays_clean"),
            ..default()
        });
        pass.set_bind_group(0, &nothing, &[]);
        pass.set_bind_group(1, &views, &[offset.offset]);
        pass.set_pipeline(blend);
        pass.set_bind_group(2, &blended, &[]);
        pass.dispatch_workgroups(half.x, half.y, 1);
        pass.set_pipeline(smooth);
        for group in &smoothed {
            pass.set_bind_group(2, group, &[]);
            pass.dispatch_workgroups(half.x, half.y, 1);
        }
        pass.set_pipeline(enlarge);
        pass.set_bind_group(2, &larger, &[]);
        pass.dispatch_workgroups(whole.x, whole.y, 1);
    }
    span.end(encoder);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_can_override_sky_fill() {
        use crate::level::part::Air;
        let mut air: Air = serde_json::from_str(r#"{"sky":"Day"}"#).unwrap();
        assert_eq!(air.ray_fill(), 0.75);
        air.sky = Sky::Plain;
        assert_eq!(air.ray_fill(), 0.4);
        air.sky = Sky::Storm;
        assert_eq!(air.ray_fill(), 0.55);
        for fill in [0.0, 0.63, 1.0] {
            air.ray_fill = fill;
            let saved: Air = serde_json::from_value(serde_json::to_value(&air).unwrap()).unwrap();
            assert_eq!(saved.ray_fill(), fill);
        }
        for fill in [-0.1, 1.1] {
            air.ray_fill = fill;
            assert_eq!(air.ray_fill(), 0.55);
            let level = crate::level::Level {
                air: air.clone(),
                ..default()
            };
            assert!(level.check().iter().any(|error| error.contains("Ray fill")));
        }
    }

    fn unfold(p: u32) -> Vec3 {
        let half = |x: u32| (x as u16 as i16) as f32 / 32767.0;
        let p = Vec2::new(half(p), half(p >> 16));
        let mut n = p.extend(1.0 - p.x.abs() - p.y.abs());
        let t = (-n.z).max(0.0);
        n.x -= if n.x >= 0.0 { t } else { -t };
        n.y -= if n.y >= 0.0 { t } else { -t };
        n.normalize()
    }

    #[test]
    fn directions_come_back_as_they_were() {
        for n in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::NEG_X,
            Vec3::NEG_Y,
            Vec3::NEG_Z,
            Vec3::new(1.0, -2.0, 0.5),
            Vec3::new(-0.3, 0.2, -0.9),
        ] {
            assert!(unfold(fold(n)).distance(n.normalize()) < 1e-3, "{n}");
        }
    }

    #[test]
    fn everything_is_as_large_as_the_shaders_think() {
        assert_eq!(size_of::<Vert>(), 32);
        assert_eq!(size_of::<Piece>(), 16);
        assert_eq!(size_of::<Look>(), 48);
        assert_eq!(size_of::<Lamp>(), 32);
        assert_eq!(size_of::<Job>(), 48);
    }

    #[test]
    fn a_mesh_is_taken_in_whole() {
        let s = Shape::of(&Cuboid::new(1.0, 2.0, 3.0).into()).unwrap();
        assert_eq!((s.verts.len(), s.index.len(), s.hang.len()), (24, 36, 0));
        assert!(s.index.iter().all(|i| *i < 24));
    }
}
