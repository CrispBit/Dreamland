// Bevy's normal physically based lighting, with the light gently pulled into bands and a rim
// light on top. `style.x` sets how strong the toon look is: 0 is plain PBR, 1 is hard cartoon.

import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::VertexOutput;
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
import bevy_pbr::prepass::io::FragmentOutput;
@if(PREPASS_PIPELINE && !(PREPASS_FRAGMENT && NORMAL_PREPASS))
import bevy_pbr::render::pbr_prepass_functions::prepass_sample_color_and_alpha_discard;
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
import bevy_pbr::render::pbr_prepass_functions::calculate_motion_vector;

@if(!PREPASS_PIPELINE && SCREEN_SPACE_AMBIENT_OCCLUSION)
import bevy_pbr::render::mesh_view_bindings::screen_space_ambient_occlusion_texture as traced;

@if(GROUND)
import package::shaders::ground::ground;
@if(!GROUND && !PREPASS_PIPELINE)
import package::shaders::close::{Close, close_on, close_at};

struct Toon {
    // rgb, strength
    rim: vec4<f32>,
    // rgb, amount: hit flashes and charge glow
    flash: vec4<f32>,
    // band strength, band count, how far faded away, unused
    style: vec4<f32>,
    // What it is made of, from 1, or 0 for nothing in particular. Below 0 that is painted on the corners of the
    // mesh. Then how many metres its pictures cover, or 0 to go by where it stands.
    close: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> toon: Toon;

// Faded away in a fine pattern of holes, so it still sorts and casts light like a solid.
fn fade(at: vec2<f32>) {
    if toon.style.z > 0.0 {
        let p = vec2<u32>(at) % 4u;
        var bayer = array<f32, 16>(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
        if (bayer[p.y * 4u + p.x] + 0.5) / 16.0 < toon.style.z {
            discard;
        }
    }
}

// How rough it is, for what it mirrors. There is room for four steps, so the points in between take turns.
fn dull(rough: f32, at: vec2<f32>) -> f32 {
    let steps = saturate((rough - 0.08) / 0.66) * 3.0;
    return min(floor(steps + fract(52.9829189 * fract(dot(floor(at), vec2(0.06711056, 0.00583715))))), 3.0) / 3.0;
}

// How much of the light from ahead a surface gives back, a good guess by Karis.
fn gives_back(f0: vec3<f32>, rough: f32, facing: f32) -> vec3<f32> {
    let r = rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
    let ab = vec2(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + ab.y;
}

// For a shadow, where only holes matter.
@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) {
    prepass_sample_color_and_alpha_discard(in);
}
// How far away it is and how it moves, without which way it faces: then there is nothing here that says so.
@elif(PREPASS_PIPELINE && !NORMAL_PREPASS)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    prepass_sample_color_and_alpha_discard(in);
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
// That is a shadow again, on WebGL.
@if(!UNCLIPPED_DEPTH_ORTHO_EMULATION)
    fade(in.position.xy);
    var out: FragmentOutput;
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
    return out;
}
@else
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
@if(GROUND) {
@if(VERTEX_COLORS) {
    let g = ground(in.world_position.xyz, normalize(in.world_normal), in.color, distance(in.world_position.xyz, view.world_position.xyz));
    pbr.material.base_color = vec4<f32>(g.color, 1.0);
    pbr.material.perceptual_roughness = g.rough;
    pbr.N = g.normal;
}
}
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);

@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    fade(in.position.xy);

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
@if(NORMAL_PREPASS)
    out.normal = vec4(pbr.N * 0.5 + 0.5, dull(pbr.material.perceptual_roughness, in.position.xy));
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
} @else {
    var fuzz = 0.0;
@if(!GROUND) {
    var kind = i32(toon.close.x + 0.5) - 1;
@if(VERTEX_COLORS) {
    if toon.close.x < 0.0 {
        kind = i32(in.color.a * 16.0 + 0.5) - 1;
    }
}
    // How far it is to the points next to this one. Browsers only allow asking for it out here.
    let px = dpdx(in.world_position.xyz);
    let py = dpdy(in.world_position.xyz);
@if(VERTEX_UVS_A) {
    let ux = dpdx(in.uv);
    let uy = dpdy(in.uv);
}
    if kind >= 0 {
        var c: Close;
@if(VERTEX_UVS_A) {
        if toon.close.y != 0.0 {
            c = close_on(kind, pbr.N, in.uv, toon.close.y, px, py, ux, uy);
        } else {
            c = close_at(kind, pbr.N, normalize(in.world_normal), in.world_position.xyz, px, py);
        }
}
@else {
        c = close_at(kind, pbr.N, normalize(in.world_normal), in.world_position.xyz, px, py);
}
        pbr.N = c.normal;
        pbr.material.base_color = vec4(pbr.material.base_color.rgb * (1.0 + c.shade), pbr.material.base_color.a);
        pbr.material.perceptual_roughness = clamp(pbr.material.perceptual_roughness + c.rough, 0.08, 1.0);
        // Wool does not shine. Its loose ends catch the light where one looks along it.
        if kind == 0 {
            pbr.material.reflectance = vec3(0.16);
            // Light gets lost between the fibres, and its colour with it.
            let c = pbr.material.base_color.rgb;
            pbr.material.base_color = vec4(mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))) * 1.3, c, 0.80), pbr.material.base_color.a);
            fuzz = 0.40;
        } else if kind == 1 {
            fuzz = 0.18;
        }
    }
}
    // Light that was followed with rays (`rays.rs`), if there is any: what comes from things around, and what is
    // mirrored. Bevy has already taken how open it is here for its own ambient occlusion.
    var bounced = vec3(0.0);
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) {
    if textureNumLevels(traced) > 1u {
        let at = vec2<i32>(in.position.xy - view.viewport.xy);
        let soft = textureLoad(traced, at, 0);
        let sharp = textureLoad(traced, at + vec2(0, i32(textureDimensions(traced).y) / 2), 0);
        let rough = pbr.material.perceptual_roughness;
        // The rougher, the less there is to see in it, until nobody looks any more.
        let clear = 1.0 - smoothstep(0.56, 0.72, rough);
        // Things stand between it and the sky, so it cannot mirror that there.
        pbr.specular_occlusion = min(pbr.specular_occlusion, 1.0 - sharp.x * clear);
        let f0 = mix(0.16 * pbr.material.reflectance * pbr.material.reflectance, pbr.material.base_color.rgb, pbr.material.metallic);
        bounced = soft.yzw * pbr.material.base_color.rgb * (1.0 - pbr.material.metallic)
            + sharp.yzw * clear * gives_back(f0, rough, saturate(dot(pbr.N, pbr.V)));
    }
}
    out.color = apply_pbr_lighting(pbr);

    // Band the light, not the texture: divide by the surface colour's own brightness first.
    let weights = vec3<f32>(0.2126, 0.7152, 0.0722);
    let own = max(dot(pbr.material.base_color.rgb, weights), 0.02);
    let light = dot(out.color.rgb, weights) / own;
    let x = sqrt(max(light, 0.0)) * toon.style.y;
    let banded = (floor(x) + smoothstep(0.35, 0.65, fract(x))) / toon.style.y;
    let scale = mix(1.0, banded * banded / max(light, 0.001), toon.style.x);
    var rgb = out.color.rgb * clamp(scale, 0.0, 2.0) + bounced;

    // The shape's own outline, not every stitch of the fabric.
    let shape = normalize(in.world_normal);
    let edge = 1.0 - abs(dot(shape, pbr.V));
    rgb *= 1.0 + fuzz * edge * edge * edge;
    // It comes from the sky, so undersides get none.
    let sky = smoothstep(-0.45, 0.15, shape.y);
    // As bright as the light he stands in, or he looks cut out and pasted on.
    rgb += toon.rim.rgb * toon.rim.a * min(light, 1.0) * smoothstep(0.6, 0.95, edge) * sky;
    // Light on top of the real colours, strongest at the outline.
    rgb = rgb * (1.0 - 0.45 * toon.flash.a) + toon.flash.rgb * toon.flash.a * (0.10 + 0.90 * edge * edge);

    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(rgb, out.color.a));
}
    return out;
}
