// How far away everything is, for a picture larger than the one it was drawn at. For `late.rs`.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var depth: texture_depth_2d;
// How much smaller it was drawn.
@group(0) @binding(1) var<uniform> scale: vec4<f32>;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @builtin(frag_depth) f32 {
    return textureLoad(depth, vec2<i32>(in.position.xy * scale.xy), 0);
}
