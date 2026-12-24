// The shield: bright at its outline, faint cells across it, and a ring that runs out from a blow.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;

struct Shell {
    color: vec4<f32>,
    hit: vec4<f32>,
    state: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> shell: Shell;

fn hash(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

// Distance to the border between random cells on the sphere.
fn cells(p: vec3<f32>) -> f32 {
    let i = floor(p);
    var near = 9.0;
    var next = 9.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            for (var z = -1; z <= 1; z++) {
                let c = i + vec3<f32>(f32(x), f32(y), f32(z));
                let o = vec3<f32>(hash(c), hash(c + 11.0), hash(c + 23.0));
                let d = distance(p, c + o);
                if d < near {
                    next = near;
                    near = d;
                } else if d < next {
                    next = d;
                }
            }
        }
    }
    return next - near;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    let facing = abs(dot(n, v));
    let left = shell.state.x;
    let time = shell.state.y;

    let rim = pow(1.0 - facing, 2.4);
    let lines = 1.0 - smoothstep(0.02, 0.11, cells(n * 2.7 + vec3<f32>(0.0, time * 0.12, 0.0)));
    // More cracked the weaker it is.
    let cracks = lines * (0.10 + 0.55 * (1.0 - left) * (1.0 - left));

    let away = acos(clamp(dot(n, normalize(shell.hit.xyz)), -1.0, 1.0));
    let front = shell.hit.w * 0.16;
    let ripple = exp(-pow((away - front) / 0.16, 2.0)) * max(1.0 - shell.hit.w / 16.0, 0.0);
    let spot = exp(-away * away * 7.0) * max(1.0 - shell.hit.w / 10.0, 0.0);

    let flicker = 1.0 - 0.3 * (1.0 - left) * (0.5 + 0.5 * sin(time * 31.0));
    let body = 0.07 + rim * 1.25 + cracks + ripple * 1.1 + spot * 1.5;
    let color = mix(shell.color.rgb, vec3<f32>(3.0), clamp(ripple * 0.4 + spot * 0.7 + pow(rim, 3.0) * 0.4, 0.0, 1.0));
    return vec4<f32>(color * body * flicker, 0.0);
}
