// What is drawn before the picture itself: how far away everything is and which way it faces, for the shade
// in corners and under feet. The same leaves bend the same way, and what is faded away has the same holes.
// Shadows are drawn with this too, so they sway along.

import bevy_pbr::{
    prepass::{
        io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    },
    render::{mesh_functions, skinning, view_transformations::position_world_to_clip},
};

import bevy_render::globals::Globals;

@if(SWAY)
import package::shaders::wind::bend;

@group(0) @binding(1)
var<uniform> globals: Globals;

@vertex
fn vertex(raw: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(raw, raw.instance_index);
@if(SKINNED)
    let world = skinning::skin_model(v.joint_indices, v.joint_weights, raw.instance_index);
@else
    let world = mesh_functions::get_world_from_local(raw.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4<f32>(v.position, 1.0));
@if(SWAY && VERTEX_COLORS)
    out.world_position = vec4(bend(out.world_position.xyz, 1.0 - v.color.a, globals.time), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
@if(VERTEX_NORMALS && SKINNED)
    out.world_normal = skinning::skin_normals(world, v.normal);
@elif(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, raw.instance_index);
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world, v.tangent, raw.instance_index);
}
@if(VERTEX_COLORS)
    out.color = v.color;
@if(SWAY && VERTEX_COLORS)
    out.color.a = 1.0;
@if(MOTION_VECTOR_PREPASS) {
    // Where this point was one picture ago: whatever smooths edges over time goes by that.
@if(SKINNED && HAS_PREVIOUS_SKIN)
    let before = skinning::skin_prev_model(v.joint_indices, v.joint_weights, raw.instance_index);
@else
    let before = mesh_functions::get_previous_world_from_local(raw.instance_index);
    out.previous_world_position = mesh_functions::mesh_position_local_to_world(before, vec4<f32>(v.position, 1.0));
@if(SWAY && VERTEX_COLORS)
    out.previous_world_position = vec4(bend(out.previous_world_position.xyz, 1.0 - v.color.a, globals.time - globals.delta_time), 1.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = raw.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        raw.instance_index, mesh_functions::get_world_from_local(raw.instance_index)[3]);
    return out;
}
