// A wormhole: nothing in the middle, a hot rim, and arms of light wound into it.

import bevy_pbr::render::forward_io::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> state: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// Smooth noise that meets itself after `turns` cells along x.
fn noise(p: vec2<f32>, turns: f32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let x0 = i.x - turns * floor(i.x / turns);
    let x1 = i.x + 1.0 - turns * floor((i.x + 1.0) / turns);
    let low = mix(hash(vec2<f32>(x0, i.y)), hash(vec2<f32>(x1, i.y)), u.x);
    let high = mix(hash(vec2<f32>(x0, i.y + 1.0)), hash(vec2<f32>(x1, i.y + 1.0)), u.x);
    return mix(low, high, u.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;
    let r = max(length(p), 0.001);
    let open = clamp(state.x, 0.0, 1.0);
    let time = state.y;
    let way = state.z;

    // Further in is further round, and everything runs toward the middle.
    let turn = atan2(p.y, p.x) / 6.2831853 + 0.5;
    let depth = log(r);
    let wound = turn + depth * 0.42 + time * 0.9 * way;
    let runs = depth * 2.6 + time * 3.4 * way;
    let broad = noise(vec2<f32>(fract(wound) * 7.0, runs), 7.0);
    let fine = noise(vec2<f32>(fract(wound) * 23.0, runs * 2.3), 23.0);
    let arms = smoothstep(0.35, 0.95, broad * 0.7 + fine * 0.45);

    let edge = 0.46 * open;
    let uneven = edge * (1.0 + 0.10 * (broad - 0.5));
    let dark = 1.0 - smoothstep(uneven * 0.86, uneven * 1.12, r);
    let rim = exp(-pow((r - uneven * 1.06) / 0.035, 2.0));
    let round = 1.0 - smoothstep(edge, 0.98, r);
    let halo = round * round;

    let blue = vec3<f32>(0.16, 0.72, 2.8);
    let white = vec3<f32>(1.9, 2.9, 4.2);
    let out = 1.0 - dark;
    var light = blue * out * (arms * halo * 1.9 + halo * 0.12) + white * (rim * (0.5 + 0.8 * fine) + out * arms * halo * halo * 0.3);
    // A little of it goes on into the dark, and gets lost there.
    light += blue * dark * arms * pow(clamp(r / max(uneven, 0.01), 0.0, 1.0), 5.0) * 0.5;
    // The air round it is darker too, or the light would be lost before a bright sky.
    let hides = clamp(dark + halo * (0.35 + 0.35 * arms), 0.0, 1.0);
    return vec4<f32>(light * open, hides * smoothstep(0.0, 0.3, open));
}
