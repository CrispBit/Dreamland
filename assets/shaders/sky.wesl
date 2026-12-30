// Dusk above a sea of clouds, seen from the floating stage. Drawn on a ball around the camera.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::{globals, view};

// xyz toward the sun, w: 0 the stage at dusk, 1 the hazy day over the jungle
@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> sun: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

fn fbm(start: vec2<f32>) -> f32 {
    var p = start;
    var sum = 0.0;
    @if(WEBGL2)
    const layers = 3;
    @else
    const layers = 5;
    var amp = select(0.5, 0.5 * (31.0 / 28.0), layers == 3);
    for (var i = 0; i < layers; i++) {
        sum += noise(p) * amp;
        p = mat2x2<f32>(1.6, 1.2, -1.2, 1.6) * p + 3.7;
        amp *= 0.5;
    }
    return sum;
}

fn air(d: vec3<f32>) -> vec3<f32> {
    let up = max(d.y, 0.0);
    let toward = max(dot(normalize(d.xz + vec2(1e-5)), normalize(sun.xz)), 0.0);
    let horizon = mix(vec3(0.085, 0.115, 0.215), vec3(0.88, 0.36, 0.15), pow(toward, 5.0) * 0.9);
    let middle = mix(vec3(0.035, 0.06, 0.15), vec3(0.17, 0.12, 0.20), toward * toward * 0.8);
    var c = mix(horizon, middle, smoothstep(0.0, 0.26, up));
    // Across from the sun the last light lies in a rose band over the blue shadow of the earth.
    let across = max(-dot(normalize(d.xz + vec2(1e-5)), normalize(sun.xz)), 0.0);
    let band = smoothstep(0.02, 0.13, up) * (1.0 - smoothstep(0.13, 0.36, up));
    c += vec3(0.17, 0.065, 0.10) * band * (0.35 + 0.65 * across) * (1.0 - toward);
    c = mix(c, vec3(0.008, 0.016, 0.055), smoothstep(0.16, 0.85, up));
    let s = max(dot(d, normalize(sun.xyz)), 0.0);
    return c + vec3(1.0, 0.55, 0.28) * (pow(s, 14.0) * 0.30 + pow(s, 260.0) * 1.2) + vec3(9.0, 6.0, 3.6) * smoothstep(0.9993, 0.9997, s);
}

// Far lightning inside the clouds: every few seconds one of them lights up from within.
fn storm(d: vec3<f32>, high: f32, t: f32) -> vec3<f32> {
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let clock = t * (0.19 + 0.05 * k) + k * 3.7;
        let n = floor(clock);
        let age = fract(clock) * 5.0;
        let turn = hash(vec2(n, k + 1.0)) * 6.2832;
        let at = normalize(vec3(cos(turn), -0.05 - 0.16 * hash(vec2(n, k + 9.0)), sin(turn)));
        // Two or three quick flashes, the last one dying slowly.
        let flick = exp(-age * 9.0) + 0.7 * exp(-abs(age - 0.42) * 16.0) + 0.5 * exp(-abs(age - 0.62) * 9.0);
        let near = max(1.0 - distance(d, at) * 2.4, 0.0);
        sum += near * near * flick;
    }
    return vec3(0.34, 0.46, 1.0) * sum * (0.25 + 1.5 * high * high);
}

// Damp daylight: haze at the skyline the colour of the fog, broken cloud that the sun shines through.
fn day(d: vec3<f32>, t: f32) -> vec3<f32> {
    let up = max(d.y, 0.0);
    let s = max(dot(d, normalize(sun.xyz)), 0.0);
    let haze = vec3(0.214, 0.342, 0.394);
    var c = mix(haze, vec3(0.115, 0.255, 0.40), smoothstep(0.05, 0.75, up));
    c += vec3(1.0, 0.74, 0.42) * (pow(s, 6.0) * 0.10 + pow(s, 60.0) * 0.35);
    if up <= 0.02 {
        return c;
    }
    let p = d.xz / (up + 0.16) * 1.15 + vec2(t * 0.006, t * 0.002);
    let warp = vec2(fbm(p * 0.7), fbm(p * 0.7 + 5.0)) * 1.1;
    let high = fbm(p + warp);
    let toward = normalize(sun.xz) * 0.14;
    let slope = high - fbm(p + warp + toward);
    let cover = smoothstep(0.40, 0.70, high) * smoothstep(0.02, 0.22, up);
    let light = clamp(0.55 + slope * 3.0 - (high - 0.55) * 0.8, 0.0, 1.0);
    let cloud = mix(vec3(0.20, 0.29, 0.335), vec3(0.72, 0.72, 0.66), light) + vec3(0.9, 0.62, 0.34) * pow(s, 10.0) * 0.35;
    return mix(c, cloud, cover * 0.85);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = normalize(in.world_position.xyz - view.world_position.xyz);
    let t = globals.time;
    if sun.w > 0.5 {
        return vec4<f32>(day(d, t), 1.0);
    }
    var c = air(d);
    let lit = max(dot(normalize(d.xz + vec2(1e-5)), normalize(sun.xz)), 0.0);
    if d.y > 0.0 {
        // Stars where the sky is dark enough, then thin high cloud.
        let cell = floor(d.xz / (d.y + 0.35) * 190.0);
        let star = step(0.9972, hash(cell)) * (0.5 + 0.5 * hash(cell + 7.0));
        c += vec3(0.75, 0.85, 1.0) * star * smoothstep(0.35, 0.8, d.y) * 0.9;
        let p = d.xz / (d.y + 0.09);
        let band = fbm(vec2(p.x * 0.7 + t * 0.004, p.y * 1.9) + fbm(p * 0.8) * 0.9);
        let thin = smoothstep(0.50, 0.86, band) * smoothstep(0.015, 0.16, d.y);
        c = mix(c, mix(vec3(0.075, 0.095, 0.18), vec3(0.85, 0.36, 0.22), pow(lit, 3.0)), thin * 0.6);
    } else {
        // The tops of the clouds below: height from noise, lit from the sun's side.
        let p = d.xz / (-d.y + 0.012) * 1.5 + vec2(t * 0.012, t * 0.005);
        let toward = normalize(sun.xz) * 0.16;
        let warp = vec2(fbm(p * 0.6), fbm(p * 0.6 + 9.0)) * 1.3;
        let high = fbm(p + warp);
        let slope = high - fbm(p + warp + toward);
        let shade = clamp(0.42 + slope * 3.4 + (high - 0.5) * 0.9, 0.0, 1.0);
        let dark = vec3(0.022, 0.034, 0.078);
        let bright = mix(vec3(0.135, 0.165, 0.29), vec3(0.82, 0.40, 0.26), pow(lit, 3.0) * 0.9);
        let cloud = mix(dark, bright, shade);
        c = mix(c, cloud + storm(d, high, t), smoothstep(0.0, 0.13, -d.y));
    }
    return vec4<f32>(c, 1.0);
}
