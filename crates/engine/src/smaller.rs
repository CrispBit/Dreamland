//! With DLSS below full size the world is drawn into a corner of the picture, and DLSS spreads it over all of it. Some of
//! Bevy 0.20's effects do not know that and look for things where they would be at full size: ambient occlusion,
//! contact shadows and light in the air. This puts it right in their shaders as they are loaded. When nothing is
//! drawn smaller, both sizes are the same and so is the picture.

use bevy::prelude::*;
use bevy::shader::{Shader, Source};

/// Which shader, what stands there, and what should.
const WRONG: [(&str, &[(&str, &str)]); 3] = [
    (
        "ssao/ssao.wesl",
        &[
            (
                "let clip_xy = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - 2.0 * uv.y);",
                "let own = uv * view.viewport.zw / view.main_pass_viewport.zw;
                let clip_xy = vec2<f32>(own.x * 2.0 - 1.0, 1.0 - 2.0 * own.y);",
            ),
            (
                "let sample_mul = vec2<f32>(omega.x, -omega.y) * sample_scale;",
                "let sample_mul = vec2<f32>(omega.x, -omega.y) * sample_scale * view.main_pass_viewport.zw / view.viewport.zw;",
            ),
        ],
    ),
    (
        "ssr/raymarch.wesl",
        &[
            (
                "import package::render::mesh_view_bindings::depth_prepass_texture;",
                "import package::render::mesh_view_bindings::{depth_prepass_texture, view};",
            ),
            (
                "let interp_uv = ndc_to_uv(ray_point_cs.xy);",
                "let interp_uv = ndc_to_uv(ray_point_cs.xy) * view.main_pass_viewport.zw / view.viewport.zw;",
            ),
        ],
    ),
    (
        "volumetric_fog/volumetric_fog.wesl",
        &[
            ("frag_coord_to_ndc(", "own_ndc("),
            (
                "    return volumetric_fog.clip_from_local * vec4<f32>(vertex.position, 1.0);",
                "    var clip = volumetric_fog.clip_from_local * vec4<f32>(vertex.position, 1.0);
                let k = view.main_pass_viewport.zw / view.viewport.zw;
                return vec4(clip.xy * k + vec2(k.x - 1.0, 1.0 - k.y) * clip.w, clip.zw);",
            ),
            (
                "@vertex\n",
                "fn own_ndc(at: vec4<f32>) -> vec3<f32> {
                    return frag_coord_to_ndc(vec4(at.xy * view.viewport.zw / view.main_pass_viewport.zw, at.zw));
                }
                @vertex\n",
            ),
        ],
    ),
];

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, right.after(bevy::asset::AssetEventSystems));
}

fn right(mut events: MessageReader<AssetEvent<Shader>>, assets: Res<AssetServer>, mut shaders: ResMut<Assets<Shader>>) {
    for e in events.read() {
        let AssetEvent::Added { id } = e else { continue };
        let Some(path) = assets.get_path(*id) else { continue };
        let path = path.path().to_string_lossy().replace('\\', "/");
        let Some((name, all)) = WRONG.iter().find(|w| path.ends_with(w.0)) else {
            continue;
        };
        let Some(mut shader) = shaders.get_mut(*id) else { continue };
        let Source::Wesl(text) = &shader.source else { continue };
        let mut text = text.to_string();
        for (from, to) in *all {
            if !text.contains(from) {
                error!("{name} is not what it was in Bevy 0.20.1: {from}");
            }
            text = text.replace(from, to);
        }
        shader.source = Source::Wesl(text.into());
    }
}
