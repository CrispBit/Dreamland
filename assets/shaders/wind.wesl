// How leaves and grass move, for the picture, for its depth and for shadows: all three have to agree.

struct Toon {
    rim: vec4<f32>,
    flash: vec4<f32>,
    // band strength, band count, how far faded away
    style: vec4<f32>,
    // What it is made of, for close up.
    close: vec4<f32>,
    // Whoever is standing in the leaves: where their feet are, and how hard they push.
    push: array<vec4<f32>, 6>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> toon: Toon;

// Leaves and grass give way to the wind and to people. `loose` is how far a point can move, in metres.
fn bend(p: vec3<f32>, loose: f32, t: f32) -> vec3<f32> {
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
