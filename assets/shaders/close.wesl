// What a surface has close up, finer than its own pictures: fibres in wool, threads in denim, grain in
// concrete. The pictures are made by `art/detail.py`, in this order: wool, denim, skin, concrete, paint, wood,
// leather, stone. What is far away needs none, and the smaller copies of the pictures are flat by themselves.
//
// `px`, `py`, `ux` and `uy` are how far it is to the next point of the picture on the screen, in the world and
// in the layout.

@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var close_pictures: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var close_sampler: sampler;

struct Close {
    normal: vec3<f32>,
    // How high it stands here, from -1 to 1, times how much that shows in the colour and in the shine.
    shade: f32,
    rough: f32,
}

// Metres one picture covers, how much it leans, how much it shades, how much it changes the shine.
fn made_of(kind: i32) -> vec4<f32> {
    var all = array<vec4<f32>, 8>(
        vec4(0.085, 1.00, 0.34, 0.10),
        vec4(0.055, 0.80, 0.30, 0.08),
        vec4(0.045, 0.32, 0.07, 0.10),
        vec4(0.50, 0.75, 0.20, 0.14),
        vec4(0.55, 0.42, 0.07, 0.22),
        vec4(0.45, 0.70, 0.22, 0.12),
        vec4(0.075, 0.50, 0.12, 0.16),
        vec4(0.80, 0.95, 0.26, 0.12),
    );
    return all[clamp(kind, 0, 7)];
}

// By the model's own layout, for whoever moves. `metres` is what the whole of it covers.
fn close_on(kind: i32, normal: vec3<f32>, uv: vec2<f32>, metres: f32, px: vec3<f32>, py: vec3<f32>, ux: vec2<f32>, uy: vec2<f32>) -> Close {
    let m = made_of(kind);
    let size = metres / m.x;
    let s = textureSampleGrad(close_pictures, close_sampler, uv * size, kind, ux * size, uy * size).rgb * 2.0 - 1.0;
    // Which way the picture runs over the surface.
    let across = cross(py, normal);
    let along = cross(normal, px);
    let t = across * ux.x + along * uy.x;
    let b = across * ux.y + along * uy.y;
    let k = 1.0 / sqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
    return Close(normalize(normal + (t * s.x - b * s.y) * k * m.y), s.z * m.z, -s.z * m.w);
}

// By where it stands, for walls and floors: from the side it faces most.
fn close_at(kind: i32, normal: vec3<f32>, shape: vec3<f32>, world: vec3<f32>, px: vec3<f32>, py: vec3<f32>) -> Close {
    let m = made_of(kind);
    let p = world / m.x;
    let dx = px / m.x;
    let dy = py / m.x;
    let a = abs(shape);
    var w = pow(a, vec3(6.0));
    w /= w.x + w.y + w.z;
    let x = textureSampleGrad(close_pictures, close_sampler, p.zy, kind, dx.zy, dy.zy).rgb * 2.0 - 1.0;
    let y = textureSampleGrad(close_pictures, close_sampler, p.xz, kind, dx.xz, dy.xz).rgb * 2.0 - 1.0;
    let z = textureSampleGrad(close_pictures, close_sampler, p.xy, kind, dx.xy, dy.xy).rgb * 2.0 - 1.0;
    let lean = vec3(0.0, x.y, x.x) * w.x + vec3(y.x, 0.0, y.y) * w.y + vec3(z.x, z.y, 0.0) * w.z;
    let high = x.z * w.x + y.z * w.y + z.z * w.z;
    return Close(normalize(normal + (lean - normal * dot(lean, normal)) * m.y), high * m.z, -high * m.w);
}
