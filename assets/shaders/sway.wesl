// The vertex half of the toon material: Bevy's own, and what makes leaves and grass sway.

import bevy_pbr::render::{
    mesh_functions,
    skinning,
    forward_io::{Vertex, decompress_vertex},
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};

@if(SWAY)
import package::shaders::wind::bend;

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
    out.world_position = vec4(bend(out.world_position.xyz, 1.0 - v.color.a, globals.time), 1.0);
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
    return out;
}
