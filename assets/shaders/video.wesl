// The way out of the console: 6 bits a colour with an ordered dither, a blur across three lines that
// kept televisions from flickering, then a soft stretch to the size of the screen.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var picture: texture_2d<f32>;

fn stored(at: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let p = clamp(at, vec2(0), size - 1);
    let c = pow(max(textureLoad(picture, p, 0).rgb, vec3(0.0)), vec3(1.0 / 2.2));
    var bayer = array<f32, 16>(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
    let d = (bayer[(p.y % 4) * 4 + p.x % 4] + 0.5) / 16.0;
    return min(floor(c * 63.0 + d), vec3(63.0)) / 63.0;
}

fn line(at: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    return stored(at - vec2(0, 1), size) * 0.20 + stored(at, size) * 0.60 + stored(at + vec2(0, 1), size) * 0.20;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let p = in.uv * vec2<f32>(size) - 0.5;
    let i = vec2<i32>(floor(p));
    // Between plain blocks and a full blur: each pixel still has a middle.
    let f = smoothstep(vec2(0.12), vec2(0.88), fract(p));
    let c = mix(
        mix(line(i, size), line(i + vec2(1, 0), size), f.x),
        mix(line(i + vec2(0, 1), size), line(i + vec2(1, 1), size), f.x),
        f.y,
    );
    return vec4<f32>(pow(c, vec3(2.2)), 1.0);
}
