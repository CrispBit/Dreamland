// Bevy's normal physically based lighting, with the light gently pulled into bands and a rim
// light on top. `style.x` sets how strong the toon look is: 0 is plain PBR, 1 is hard cartoon.

import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(GROUND)
import package::shaders::ground::ground;

struct Toon {
    // rgb, strength
    rim: vec4<f32>,
    // rgb, amount: hit flashes and charge glow
    flash: vec4<f32>,
    // band strength, band count, how far faded away, unused
    style: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> toon: Toon;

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

    // Faded away in a fine pattern of holes, so it still sorts and casts light like a solid.
    if toon.style.z > 0.0 {
        let p = vec2<u32>(in.position.xy) % 4u;
        var bayer = array<f32, 16>(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
        if (bayer[p.y * 4u + p.x] + 0.5) / 16.0 < toon.style.z {
            discard;
        }
    }

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr);
} @else {
    out.color = apply_pbr_lighting(pbr);

    // Band the light, not the texture: divide by the surface colour's own brightness first.
    let weights = vec3<f32>(0.2126, 0.7152, 0.0722);
    let own = max(dot(pbr.material.base_color.rgb, weights), 0.02);
    let light = dot(out.color.rgb, weights) / own;
    let x = sqrt(max(light, 0.0)) * toon.style.y;
    let banded = (floor(x) + smoothstep(0.35, 0.65, fract(x))) / toon.style.y;
    let scale = mix(1.0, banded * banded / max(light, 0.001), toon.style.x);
    var rgb = out.color.rgb * clamp(scale, 0.0, 2.0);

    // The shape's own outline, not every stitch of the fabric.
    let shape = normalize(in.world_normal);
    let edge = 1.0 - abs(dot(shape, pbr.V));
    // It comes from the sky, so undersides get none.
    let sky = smoothstep(-0.45, 0.15, shape.y);
    rgb += toon.rim.rgb * toon.rim.a * smoothstep(0.6, 0.95, edge) * sky;
    // Light on top of the real colours, strongest at the outline.
    rgb = rgb * (1.0 - 0.45 * toon.flash.a) + toon.flash.rgb * toon.flash.a * (0.10 + 0.90 * edge * edge);

    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(rgb, out.color.a));
}
    return out;
}
