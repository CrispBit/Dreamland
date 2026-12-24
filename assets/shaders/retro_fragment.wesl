// The pixel half of the retro look: what a GameCube could do with a texture, the light worked out at
// the corners, one reflection picture and one shadow picture. No per-pixel lighting anywhere.

import bevy_pbr::render::{
    mesh_view_bindings::{view, lights},
    pbr_bindings,
    shadows,
};

struct Toon {
    rim: vec4<f32>,
    flash: vec4<f32>,
    style: vec4<f32>,
    push: array<vec4<f32>, 6>,
    ambient: vec4<f32>,
    fog: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> toon: Toon;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @location(8) lit: vec3<f32>,
    @location(9) seen: vec3<f32>,
}

// Everything is mixed in screen colours, not in real light: that is where the punchy, slightly
// burnt look of the time comes from.
fn screen(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3(0.0), vec3(1.0)), vec3(1.0 / 2.2));
}

// A small picture of a sky over a horizon, looked up by which way the surface faces the camera. It
// turns with the camera and not with the world, as those reflections always did.
fn reflection(n: vec3<f32>) -> vec3<f32> {
    let e = floor(n.xy * 16.0 + 0.5) / 16.0;
    let up = mix(e.y, n.y, 0.7);
    var c = mix(vec3(0.16, 0.14, 0.17), vec3(0.42, 0.52, 0.74), smoothstep(-0.12, 0.20, up));
    c = mix(c, vec3(0.92, 0.95, 1.0), smoothstep(0.35, 0.8, up));
    return c + vec3(0.9) * smoothstep(0.90, 0.97, dot(n, normalize(vec3(0.35, 0.6, 0.72))));
}

@fragment
fn fragment(in: Corner, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    // Screen-door transparency.
    if toon.style.z > 0.0 {
        let p = vec2<u32>(in.position.xy) % 4u;
        var bayer = array<f32, 16>(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
        if (bayer[p.y * 4u + p.x] + 0.5) / 16.0 < toon.style.z {
            discard;
        }
    }
    let m = pbr_bindings::material;
    var texel = vec4<f32>(1.0, 1.0, 1.0, m.metallic);
@if(VERTEX_UVS_A) {
    if (m.flags & 1u) != 0u {
        texel = textureSample(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, in.uv);
    }
}
@if(VERTEX_COLORS) {
    texel = vec4<f32>(texel.rgb * in.color.rgb, texel.a);
}
    let paint = screen(texel.rgb * m.base_color.rgb);
    let shine = texel.a;
    let n = normalize(in.seen) * select(-1.0, 1.0, is_front);
    let person = toon.rim.a > 0.0;

    var c = paint * in.lit * select(1.32, 1.14, person);
    // One flat, coarse shadow. Fighters cast it but do not wear it.
    if !person {
        let depth = (view.view_from_world * in.world_position).z;
        let up = normalize(in.world_normal);
        for (var i = 0u; i < lights.n_directional_lights; i++) {
            if (lights.directional_lights[i].flags & 1u) == 0u {
                continue;
            }
            let s = shadows::fetch_directional_shadow(i, in.world_position, up, depth, in.position.xy);
            let faces = smoothstep(0.0, 0.2, dot(up, lights.directional_lights[i].direction_to_light));
            c *= mix(vec3(1.0), vec3(0.46, 0.48, 0.60), (1.0 - s) * faces);
        }
    }
    c = mix(c, c * 0.55 + reflection(n) * (0.25 + 0.75 * in.lit) * 0.62, shine * select(0.32, 0.75, person));
    // A bright edge picked from a ramp.
    let edge = 1.0 - clamp(n.z, 0.0, 1.0);
    if person {
        c += toon.rim.rgb * smoothstep(0.62, 0.95, edge) * 0.55 * smoothstep(-0.4, 0.3, n.y);
    }
    // Lamps are brighter than white in the modern look. Keep their colour instead.
    var glow = m.emissive.rgb;
@if(VERTEX_UVS_A) {
    if (m.flags & 2u) != 0u {
        glow *= textureSample(pbr_bindings::emissive_texture, pbr_bindings::emissive_sampler, in.uv).rgb;
    }
}
    c += screen(glow / max(1.0, max(glow.r, max(glow.g, glow.b))));
    c = mix(c, clamp(toon.flash.rgb, vec3(0.0), vec3(1.0)), toon.flash.a * (0.35 + 0.65 * edge));
    if toon.fog.w > 0.0 {
        let far = distance(in.world_position.xyz, view.world_position.xyz);
        c = mix(c, screen(toon.fog.rgb), smoothstep(0.15, 0.92, far / toon.fog.w) * 0.9);
    }
    return vec4<f32>(pow(clamp(c, vec3(0.0), vec3(1.0)), vec3(2.2)), 1.0);
}
