//! With DLSS below full size the world is drawn into a corner of the picture, and DLSS spreads it over all of it. Some of
//! Bevy 0.20's effects do not know that and look for things where they would be at full size: ambient occlusion,
//! contact shadows and light in the air. This puts it right in their shaders as they are loaded. When nothing is
//! drawn smaller, both sizes are the same and so is the picture.
//!
//! And the shadow of a sun: Bevy's soft ones do not know how large anything is, so they are as wide as it happens to
//! come out, and change where one part of the shadow ends and the next begins. Here they go by metres.

use bevy::prelude::*;
use bevy::shader::{Shader, Source};

/// Which shader, what stands there, and what should.
const WRONG: [(&str, &[(&str, &str)]); 5] = [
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
    (
        "render/shadows.wesl",
        &[
            (
                "return sample_shadow_map_pcss(\n            light_local.xy,",
                "return sample_shadow_map_sun(\n            (*cascade).clip_from_world,\n            surface_normal,\n            light_local.xy,",
            ),
            (
                "sample_shadow_map, sample_shadow_map_pcss,",
                "sample_shadow_map, sample_shadow_map_pcss, sample_shadow_map_sun,",
            ),
        ],
    ),
    (
        "render/shadow_sampling.wesl",
        &[("/// Performs one sample of the blocker search. This variation of the blocker", SUN)],
    ),
];

/// First how far above this point whatever is in the way is, on average, then a look at as wide a piece of the shadow
/// as a sun of this size blurs over that distance.
const SUN: &str = "
fn sample_shadow_map_sun(
    clip_from_world: mat4x4<f32>,
    surface_normal: vec3<f32>,
    light_local: vec2<f32>,
    depth: f32,
    array_index: i32,
    frag_coord_xy: vec2<f32>,
    texel_size: f32,
    light_size: f32,
) -> f32 {
    let x = vec3(clip_from_world[0].x, clip_from_world[1].x, clip_from_world[2].x);
    let y = vec3(clip_from_world[0].y, clip_from_world[1].y, clip_from_world[2].y);
    let z = vec3(clip_from_world[0].z, clip_from_world[1].z, clip_from_world[2].z);
    let per_metre = vec3(length(x), length(y), length(z));
    // The surface is not flat to the light, so next to this point it is nearer or further.
    let n = vec3(dot(surface_normal, x), dot(surface_normal, y), dot(surface_normal, z)) / per_metre;
    let lean = -n.xy / (sign(n.z + 1e-6) * max(abs(n.z), 0.2)) * per_metre.z * vec2(2.0, -2.0) / per_metre.xy;
    let metre = 0.5 * per_metre.x;
    let widest = 0.30 * metre;
    @if(SHADOW_FILTER_METHOD_TEMPORAL)
    let turn = 2.0 * PI * interleaved_gradient_noise(frag_coord_xy, view_bindings::globals.frame_count);
    @else
    let turn = 2.0 * PI * interleaved_gradient_noise(frag_coord_xy, 1u);
    let slack = 0.004 * per_metre.z;

    var sum = vec2(0.0);
    for (var i = 0; i < 12; i++) {
        let a = turn + f32(i) * 2.399963;
        let o = vec2(cos(a), sin(a)) * (f32(i) + 0.5) / 12.0 * widest;
        sum += search_for_blockers_in_shadow_map_hardware(light_local + o, depth + dot(lean, o) + slack, array_index);
    }
    if sum.y == 0.0 {
        return 1.0;
    }
    let above = max(sum.x / sum.y - depth, 0.0) / per_metre.z;
    let wide = clamp(above * light_size * metre, 0.8 * texel_size * metre, widest);
    var lit = 0.0;
    for (var i = 0; i < 12; i++) {
        let a = turn + f32(i) * 2.399963;
        let o = vec2(cos(a), sin(a)) * sqrt((f32(i) + 0.5) / 12.0) * wide;
        lit += sample_shadow_map_hardware(light_local + o, depth + dot(lean, o), array_index);
    }
    return lit / 12.0;
}

/// Performs one sample of the blocker search. This variation of the blocker";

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
