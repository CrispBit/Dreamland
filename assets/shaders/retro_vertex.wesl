// The vertex half of the toon material. Normally the same as Bevy's own. In retro mode it also does
// all of the lighting, once per corner, the way the GameCube's fixed hardware did: a few lamps
// for each place, colours multiplied as they are on screen and cut off at full white.

import bevy_pbr::render::{
    mesh_functions,
    skinning,
    forward_io::{Vertex, decompress_vertex},
    mesh_view_bindings::{view, globals},
    view_transformations::position_world_to_clip,
};

struct Toon {
    rim: vec4<f32>,
    flash: vec4<f32>,
    // band strength, band count, how far faded away
    style: vec4<f32>,
    // Whoever is standing in the leaves: where their feet are, and how hard they push.
    push: array<vec4<f32>, 6>,
    // The light from everywhere and how many lamps, then what the distance fades to and how far.
    ambient: vec4<f32>,
    fog: vec4<f32>,
    // Two for each lamp: where it is and how far it reaches (0: a sun, that way), then its colour.
    lamps: array<vec4<f32>, 24>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> toon: Toon;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS)
    @location(4) world_tangent: vec4<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
    @if(RETRO)
    @location(8) lit: vec3<f32>,
    // The normal as the camera sees it, for the painted reflections.
    @if(RETRO)
    @location(9) seen: vec3<f32>,
}

fn sun(n: vec3<f32>, toward: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    return color * max(dot(n, normalize(toward)), 0.0);
}

fn lamp(n: vec3<f32>, p: vec3<f32>, at: vec3<f32>, reach: f32, color: vec3<f32>) -> vec3<f32> {
    let d = at - p;
    let far = clamp(1.0 - length(d) / reach, 0.0, 1.0);
    return color * max(dot(n, normalize(d)), 0.0) * far;
}

fn lamps(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var c = toon.ambient.rgb;
    for (var i = 0u; i < u32(toon.ambient.w); i++) {
        let at = toon.lamps[i * 2u];
        let color = toon.lamps[i * 2u + 1u].rgb;
        if at.w == 0.0 {
            c += sun(n, at.xyz, color);
        } else {
            c += lamp(n, p, at.xyz, at.w, color);
        }
    }
    return min(c, vec3(1.0));
}

// Leaves and grass give way to the wind and to people. `loose` is how far a point can move, in metres.
@if(SWAY)
fn bend(p: vec3<f32>, loose: f32) -> vec3<f32> {
    let t = globals.time;
    // Gusts roll over the ground, and everything trembles a little by itself.
    let gust = 0.55 + 0.45 * sin(dot(p.xz, vec2(0.31, 0.22)) - t * 1.1) * sin(dot(p.xz, vec2(-0.13, 0.19)) - t * 0.53);
    let shiver = vec2(sin(t * 3.1 + p.x * 4.3 + p.z * 2.9), sin(t * 2.6 + p.z * 5.1 - p.x * 1.7));
    var by = vec3(0.24, 0.0, 0.17) * gust + vec3(shiver.x, 0.0, shiver.y) * 0.07 * (0.4 + gust);
    for (var i = 0; i < 6; i++) {
        let who = toon.push[i];
        let d = p.xz - who.xz;
        let l = max(length(d), 0.001);
        let tall = smoothstep(-0.6, -0.1, p.y - who.y) * (1.0 - smoothstep(1.5, 2.0, p.y - who.y));
        let k = who.w * tall * (1.0 - smoothstep(0.10, 0.62, l));
        by += vec3(d.x / l, -0.75, d.y / l) * k * 0.95;
    }
    return p + by * loose;
}

@vertex
fn vertex(raw: Vertex) -> Corner {
    var out: Corner;
    let v = decompress_vertex(raw, raw.instance_index);
@if(SKINNED)
    let world = skinning::skin_model(v.joint_indices, v.joint_weights, raw.instance_index);
@else
    let world = mesh_functions::get_world_from_local(raw.instance_index);

@if(VERTEX_NORMALS && SKINNED)
    out.world_normal = skinning::skin_normals(world, v.normal);
@if(VERTEX_NORMALS && !SKINNED)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4<f32>(v.position, 1.0));
@if(SWAY && VERTEX_COLORS)
    out.world_position = vec4(bend(out.world_position.xyz, 1.0 - v.color.a), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world, v.tangent, raw.instance_index);
@if(VERTEX_COLORS)
    out.color = v.color;
@if(SWAY && VERTEX_COLORS)
    out.color.a = 1.0;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = raw.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        raw.instance_index, mesh_functions::get_world_from_local(raw.instance_index)[3]);
@if(RETRO) {
    let n = normalize(out.world_normal);
    out.lit = lamps(out.world_position.xyz, n);
    out.seen = (view.view_from_world * vec4<f32>(n, 0.0)).xyz;
}
    return out;
}
