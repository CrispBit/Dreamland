// Four kinds of ground, blended by what is painted on the corners of the mesh: how much is dirt,
// fallen leaves and rubble, with grass for the rest, and how dark it is there. Whatever stands
// highest wins, so grass grows between stones and leaves lie on top of dirt, instead of one picture
// fading into another. The pictures are made by `art/ground.py`.

@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var color_pictures: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var shape_pictures: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var picture_sampler: sampler;

const METRES: f32 = 2.6;

struct Ground {
    color: vec3<f32>,
    normal: vec3<f32>,
    rough: f32,
}

struct Layer {
    color: vec3<f32>,
    // Which way it leans in x and z, and its height.
    shape: vec3<f32>,
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn cloud(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// The same picture twice, the second time turned and a little larger, each showing where the other
// does not. That is what stops it from looking like tiles.
fn layer(i: i32, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, swap: f32) -> Layer {
    let turn = mat2x2<f32>(0.7986, 0.6018, -0.6018, 0.7986);
    let k = 0.81;
    let b = turn * at * k + vec2(0.37, 0.61);
    let ca = textureSampleGrad(color_pictures, picture_sampler, at, i, dx, dy).rgb;
    let cb = textureSampleGrad(color_pictures, picture_sampler, b, i, turn * dx * k, turn * dy * k).rgb;
    let sa = textureSampleGrad(shape_pictures, picture_sampler, at, i, dx, dy).rgb;
    let sb = textureSampleGrad(shape_pictures, picture_sampler, b, i, turn * dx * k, turn * dy * k).rgb;
    // The picture's y runs up, the texture's down.
    let la = (sa.rg * 2.0 - 1.0) * vec2(1.0, -1.0);
    let lb = ((sb.rg * 2.0 - 1.0) * vec2(1.0, -1.0)) * turn;
    let t = smoothstep(0.35, 0.65, swap + (sb.b - sa.b) * 0.35);
    return Layer(mix(ca, cb, t), vec3(mix(la, lb, t), mix(sa.b, sb.b, t)));
}

fn ground(world: vec3<f32>, up: vec3<f32>, painted: vec4<f32>, distance: f32) -> Ground {
    let at = world.xz / METRES;
    let dx = dpdx(at);
    let dy = dpdy(at);
    let swap = cloud(world.xz * 0.55) * 0.65 + cloud(world.xz * 1.7 + 9.0) * 0.35;

    // The corners are far apart, so break the edges up in between.
    let ragged = (cloud(world.xz * 2.3) + cloud(world.xz * 6.1) * 0.6 + cloud(world.xz * 17.0) * 0.4 - 1.0) * 0.42;
    let some = painted.rgb * (1.0 - painted.rgb) * 4.0;
    let p = clamp(painted.rgb + ragged * some, vec3(0.0), vec3(1.0));
    var weight = vec4(0.0);
    weight.w = p.b;
    weight.z = p.g * (1.0 - weight.w);
    weight.y = p.r * (1.0 - weight.w) * (1.0 - p.g * 0.8);
    weight.x = max(1.0 - weight.y - weight.z - weight.w, 0.0);

    // Under a warm sun, fresh grass and clay come out louder than they are.
    var toned = array<vec3<f32>, 4>(vec3(0.62, 0.66, 0.72), vec3(0.70, 0.74, 0.82), vec3(1.0), vec3(1.0));
    var layers: array<Layer, 4>;
    var high = array<f32, 4>(-9.0, -9.0, -9.0, -9.0);
    var top = -9.0;
    for (var i = 0; i < 4; i++) {
        if weight[i] > 0.01 {
            layers[i] = layer(i, at, dx, dy, swap);
            layers[i].color *= toned[i];
            high[i] = layers[i].shape.z * 0.85 + weight[i] * 1.35;
            top = max(top, high[i]);
        }
    }
    var color = vec3(0.0);
    var lean = vec2(0.0);
    var rough = 0.0;
    var sum = 0.0;
    let roughness = array<f32, 4>(0.88, 0.94, 0.82, 0.90);
    for (var i = 0; i < 4; i++) {
        let w = max(high[i] - top + 0.22, 0.0) * step(0.01, weight[i]);
        if w > 0.0 {
            color += layers[i].color * w;
            lean += layers[i].shape.xy * w;
            rough += roughness[i] * w;
            sum += w;
        }
    }
    color /= sum;
    lean /= sum;

    // Broad patches that are drier, greener or darker, larger than any picture.
    let broad = cloud(world.xz * 0.13 + 4.0);
    let patches = cloud(world.xz * 0.42 + 17.0);
    color *= mix(vec3(0.58, 0.70, 0.62), vec3(1.08, 0.98, 0.84), smoothstep(0.12, 0.88, broad * 0.6 + patches * 0.4));
    // Clumps an arm wide, lusher in the middle: they show most from where the fight is seen.
    let clump = cloud(world.xz * 1.15 + 31.0) * 0.6 + cloud(world.xz * 3.1 + 5.0) * 0.4;
    color *= mix(vec3(1.0), mix(vec3(0.72, 0.84, 0.74), vec3(1.10, 1.05, 0.98), smoothstep(0.25, 0.75, clump)), clamp(weight.x * 1.2, 0.0, 1.0));
    // Damp shade under walls and boxes.
    color *= painted.a * painted.a;
    let wet = 1.0 - painted.a;

    let strong = 1.1 * (1.0 - smoothstep(14.0, 60.0, distance) * 0.6);
    let across = normalize(vec3(1.0, 0.0, 0.0) - up * up.x);
    let along = cross(across, up);
    let normal = normalize(up + (across * lean.x + along * lean.y) * strong);
    return Ground(color, normal, clamp(rough / sum - wet * 0.25, 0.3, 1.0));
}
