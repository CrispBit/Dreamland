//! The slight toon shade over realistic materials. See `assets/shaders/toon.wesl`.

use bevy::image::{ImageArrayLayout, ImageLoaderSettings};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::shader::ShaderRef;
use std::sync::OnceLock;

pub type Toon = ExtendedMaterial<StandardMaterial, ToonExt>;

#[derive(ShaderType, Reflect, Debug, Clone, Copy)]
pub struct ToonParams {
    pub rim: Vec4,
    pub flash: Vec4,
    /// Band strength, band count, and how far faded away.
    pub style: Vec4,
    /// Feet that push leaves aside, and how hard. Only for materials that sway.
    pub push: [Vec4; 6],
    pub lamps: Lamps,
}

/// How many lamps retro mode has. More than that console could do.
pub const LAMPS: usize = 12;

/// The light of a place, for retro mode: colours as they are on screen.
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Default)]
pub struct Lamps {
    /// The light from everywhere, and how many lamps there are.
    pub ambient: Vec4,
    /// What the distance fades to, and how far away. 0 for no fog.
    pub fog: Vec4,
    /// Two for each: where it is and how far it reaches, or the way to it and 0 for a sun. Then its colour.
    pub all: [Vec4; LAMPS * 2],
}

impl Lamps {
    fn add(&mut self, at: Vec4, color: Vec3) {
        let n = self.ambient.w as usize;
        if n < LAMPS {
            (self.all[n * 2], self.all[n * 2 + 1]) = (at, color.extend(0.0));
            self.ambient.w += 1.0;
        }
    }
    pub fn add_sun(&mut self, toward: Vec3, color: Vec3) {
        self.add(toward.normalize().extend(0.0), color);
    }
    pub fn add_lamp(&mut self, at: Vec3, reach: f32, color: Vec3) {
        self.add(at.extend(reach.max(0.01)), color);
    }
}

impl Default for ToonParams {
    fn default() -> Self {
        Self {
            rim: Vec4::new(0.35, 0.5, 0.9, 0.5),
            flash: Vec4::ZERO,
            style: Vec4::new(0.55, 3.0, 0.0, 0.0),
            push: [Vec4::ZERO; 6],
            lamps: Lamps::default(),
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(Era)]
pub struct ToonExt {
    #[uniform(100, visibility(vertex, fragment))]
    pub params: ToonParams,
    pub retro: bool,
    /// Moves with the wind.
    pub sway: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Era {
    retro: bool,
    sway: bool,
}

impl From<&ToonExt> for Era {
    fn from(e: &ToonExt) -> Self {
        Self {
            retro: e.retro,
            sway: e.sway,
        }
    }
}

impl MaterialExtension for ToonExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/toon.wesl".into()
    }
    fn vertex_shader() -> ShaderRef {
        "shaders/retro_vertex.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.sway {
            d.vertex.shader_defs.push("SWAY".into());
        }
        if key.bind_group_data.retro {
            d.vertex.shader_defs.push("RETRO".into());
            // Shadows are drawn the usual way.
            if let Some(f) = &mut d.fragment
                && !f.shader_defs.contains(&"PREPASS_PIPELINE".into())
                && let Some(shader) = RETRO.get()
            {
                f.shader = shader.clone();
            }
        }
        Ok(())
    }
}

/// Pipelines are made where there is no asset server to ask.
static RETRO: OnceLock<Handle<Shader>> = OnceLock::new();

/// The ground outdoors: the same light, over four pictures blended by what is painted on the mesh.
/// See `assets/shaders/ground.wesl`.
pub type Soil = ExtendedMaterial<StandardMaterial, SoilExt>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct SoilExt {
    #[uniform(100, visibility(vertex, fragment))]
    pub params: ToonParams,
    #[texture(101, dimension = "2d_array")]
    #[sampler(103)]
    pub color: Handle<Image>,
    #[texture(102, dimension = "2d_array")]
    pub shape: Handle<Image>,
}

impl SoilExt {
    pub fn load(assets: &AssetServer, params: ToonParams) -> Self {
        let stack = |name: &str, srgb: bool| {
            assets
                .load_builder()
                .with_settings(move |s: &mut ImageLoaderSettings| {
                    s.is_srgb = srgb;
                    s.array_layout = Some(ImageArrayLayout::RowCount { rows: 4 });
                })
                .load(format!("ground/{name}.jpg"))
        };
        Self {
            params,
            color: stack("color", true),
            shape: stack("shape", false),
        }
    }
}

impl MaterialExtension for SoilExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/toon.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(f) = &mut d.fragment {
            f.shader_defs.push("GROUND".into());
        }
        Ok(())
    }
}

pub fn plugin(app: &mut App) {
    let _ = RETRO.set(app.world().resource::<AssetServer>().load("shaders/retro_fragment.wesl"));
    app.add_plugins((MaterialPlugin::<Toon>::default(), MaterialPlugin::<Soil>::default()));
}
