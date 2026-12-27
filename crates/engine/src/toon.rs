//! The slight toon shade over realistic materials. See `assets/shaders/toon.wesl`.

use bevy::image::{ImageArrayLayout, ImageLoaderSettings};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::shader::ShaderRef;

pub type Toon = ExtendedMaterial<StandardMaterial, ToonExt>;

#[derive(ShaderType, Reflect, Debug, Clone, Copy)]
pub struct ToonParams {
    pub rim: Vec4,
    pub flash: Vec4,
    /// Band strength, band count, and how far faded away.
    pub style: Vec4,
    /// Feet that push leaves aside, and how hard. Only for materials that sway.
    pub push: [Vec4; 6],
}

impl Default for ToonParams {
    fn default() -> Self {
        Self {
            rim: Vec4::new(0.35, 0.5, 0.9, 0.5),
            flash: Vec4::ZERO,
            style: Vec4::new(0.55, 3.0, 0.0, 0.0),
            push: [Vec4::ZERO; 6],
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(Sways)]
pub struct ToonExt {
    #[uniform(100, visibility(vertex, fragment))]
    pub params: ToonParams,
    /// Moves with the wind.
    pub sway: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sways(bool);

impl From<&ToonExt> for Sways {
    fn from(e: &ToonExt) -> Self {
        Self(e.sway)
    }
}

impl MaterialExtension for ToonExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/toon.wesl".into()
    }
    fn vertex_shader() -> ShaderRef {
        "shaders/sway.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0 {
            d.vertex.shader_defs.push("SWAY".into());
        }
        Ok(())
    }
}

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
    app.add_plugins((MaterialPlugin::<Toon>::default(), MaterialPlugin::<Soil>::default()));
}
