// Follows light backwards: from every point in the picture one ray goes out to find what light comes from there,
// and from smooth things one more to find what they mirror. One ray says little, so `rays_clean.wesl` puts many
// of them together, from the points around it and the pictures before. See `rays.rs`.

import bevy_render::view::View;

enable wgpu_ray_query;
enable wgpu_binding_array;

struct Vert {
    at: vec3<f32>,
    // Two numbers for which way it faces.
    normal: u32,
    uv: vec2<f32>,
    color: u32,
    unused: u32,
}

// One thing in the level.
struct Piece {
    verts: u32,
    index: u32,
    look: u32,
    // It has bones, so its corners are in `moving`, where they are in the world.
    moves: u32,
}

struct Look {
    color: vec4<f32>,
    // As bright as it is in the picture.
    glow: vec3<f32>,
    // Which picture is on it and which one glows, or -1.
    picture: i32,
    glows: i32,
    // Holes where the picture is thinner than this. Below 0 there are none.
    cut: f32,
    // Outdoor ground, with what it is made of painted on its corners.
    ground: u32,
    unused: u32,
}

struct Lamp {
    // Where it is, or for a sun the way to it.
    at: vec3<f32>,
    // How far it reaches. 0 for a sun.
    range: f32,
    color: vec3<f32>,
    // 0 if it throws no shadow.
    shadow: f32,
}

struct Air {
    // Light from everywhere.
    ambient: vec3<f32>,
    lamps: u32,
    // How bright the sky is.
    sky: f32,
    frame: u32,
    // Something this far away takes no light from the surroundings any more, in metres.
    reach: f32,
    // There are pictures before this one that belong to it.
    before: u32,
    // How much of the light from the surroundings is really from outside, and not made up for what rays now find.
    share: f32,
    was_clip_from_world: mat4x4<f32>,
    was_world_from_clip: mat4x4<f32>,
}

@group(0) @binding(0) var world: acceleration_structure;
@group(0) @binding(1) var<storage> still: array<Vert>;
@group(0) @binding(2) var<storage> moving: array<Vert>;
@group(0) @binding(3) var<storage> index: array<u32>;
@group(0) @binding(4) var<storage> pieces: array<Piece>;
@group(0) @binding(5) var<storage> looks: array<Look>;
@group(0) @binding(6) var<storage> lamps: array<Lamp>;
@group(0) @binding(7) var pictures: binding_array<texture_2d<f32>>;
@group(0) @binding(8) var picture_sampler: sampler;
@group(0) @binding(9) var sky: texture_cube<f32>;

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<uniform> air: Air;
@group(1) @binding(2) var depth: texture_depth_2d;
@group(1) @binding(3) var normals: texture_2d<f32>;

@group(2) @binding(0) var out_soft: texture_storage_2d<rgba16float, write>;
@group(2) @binding(1) var out_sharp: texture_storage_2d<rgba16float, write>;
@group(2) @binding(2) var out_shape: texture_storage_2d<rgba32uint, write>;

const PI: f32 = 3.14159265;
// Brighter than this is a stroke of luck that would leave a white dot.
const MOST: f32 = 5.0;
const MOST_SOFT: f32 = 1.6;
// How many rays find out about the light from all round.
const RAYS: u32 = 2u;

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

fn fold(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if n.z >= 0.0 {
        return p;
    }
    return (1.0 - abs(p.yx)) * select(vec2(-1.0), vec2(1.0), p >= vec2(0.0));
}

fn unfold(p: vec2<f32>) -> vec3<f32> {
    var n = vec3(p, 1.0 - abs(p.x) - abs(p.y));
    let t = max(-n.z, 0.0);
    n.x -= select(-t, t, n.x >= 0.0);
    n.y -= select(-t, t, n.y >= 0.0);
    return normalize(n);
}

fn hash(v: vec3<u32>) -> vec3<u32> {
    var h = v * 1664525u + 1013904223u;
    h.x += h.y * h.z;
    h.y += h.z * h.x;
    h.z += h.x * h.y;
    h ^= h >> vec3(16u);
    h.x += h.y * h.z;
    h.y += h.z * h.x;
    h.z += h.x * h.y;
    return h;
}

// Three numbers that look random. A point starts anywhere, and from one picture to the next goes where it has
// been least.
fn spread(at: vec2<u32>, which: u32, time: u32) -> vec3<f32> {
    let start = vec3<f32>(hash(vec3(at, which)) >> vec3(8u)) / 16777216.0;
    return fract(start + f32(time % 1024u) * vec3(0.8191725134, 0.6710436067, 0.5497004779));
}

fn corner(piece: Piece, i: u32) -> Vert {
    let v = index[i] + piece.verts;
    if piece.moves != 0u {
        return moving[v];
    }
    return still[v];
}

struct Triangle {
    a: Vert,
    b: Vert,
    c: Vert,
    share: vec3<f32>,
}

fn triangle(piece: Piece, which: u32, at: vec2<f32>) -> Triangle {
    let i = piece.index + which * 3u;
    return Triangle(corner(piece, i), corner(piece, i + 1u), corner(piece, i + 2u), vec3(1.0 - at.x - at.y, at));
}

fn uv(t: Triangle) -> vec2<f32> {
    return t.a.uv * t.share.x + t.b.uv * t.share.y + t.c.uv * t.share.z;
}

// A leaf is a square with a picture of a leaf on it. Is this ray through the leaf, or past it?
fn solid(custom: u32, primitive: u32, bary: vec2<f32>) -> bool {
    let piece = pieces[custom];
    let look = looks[piece.look];
    if look.cut < 0.0 || look.picture < 0 {
        return true;
    }
    return textureSampleLevel(pictures[look.picture], picture_sampler, uv(triangle(piece, primitive, bary)), 2.0).a > look.cut;
}

struct Hit {
    t: f32,
    at: vec3<f32>,
    normal: vec3<f32>,
    color: vec3<f32>,
    glow: vec3<f32>,
    // It is nothing but light, like an open door, and has no lamp in it.
    bare: bool,
    there: bool,
}

fn blocked(from_: vec3<f32>, way: vec3<f32>, far: f32) -> bool {
    var q: ray_query;
    // The first thing in the way will do.
    rayQueryInitialize(&q, world, RayDesc(0x4u, 0xFFu, 0.002, far, from_, way));
    while rayQueryProceed(&q) {
        let c = rayQueryGetCandidateIntersection(&q);
        if solid(c.instance_custom_data, c.primitive_index, c.barycentrics) {
            rayQueryConfirmIntersection(&q);
        }
    }
    return rayQueryGetCommittedIntersection(&q).kind != 0u;
}

fn follow(from_: vec3<f32>, way: vec3<f32>, far: f32, level: f32) -> Hit {
    var q: ray_query;
    rayQueryInitialize(&q, world, RayDesc(0x0u, 0xFFu, 0.002, far, from_, way));
    while rayQueryProceed(&q) {
        let c = rayQueryGetCandidateIntersection(&q);
        if solid(c.instance_custom_data, c.primitive_index, c.barycentrics) {
            rayQueryConfirmIntersection(&q);
        }
    }
    let found = rayQueryGetCommittedIntersection(&q);
    var hit: Hit;
    if found.kind == 0u {
        return hit;
    }
    let piece = pieces[found.instance_custom_data];
    let look = looks[piece.look];
    let t = triangle(piece, found.primitive_index, found.barycentrics);
    var n = unfold(unpack2x16snorm(t.a.normal)) * t.share.x + unfold(unpack2x16snorm(t.b.normal)) * t.share.y + unfold(unpack2x16snorm(t.c.normal)) * t.share.z;
    if piece.moves == 0u {
        n = (found.object_to_world * vec4(n, 0.0)).xyz;
    }
    n = normalize(n);
    let painted = unpack4x8unorm(t.a.color) * t.share.x + unpack4x8unorm(t.b.color) * t.share.y + unpack4x8unorm(t.c.color) * t.share.z;
    var color = look.color.rgb;
    var glow = look.glow;
    if look.ground != 0u {
        // About what `ground.wesl` comes to: grass, dirt, leaves and rubble.
        color = mix(mix(mix(vec3(0.060, 0.082, 0.028), vec3(0.115, 0.078, 0.047), painted.r), vec3(0.090, 0.058, 0.030), painted.g), vec3(0.140, 0.130, 0.115), painted.b) * painted.a * painted.a;
    } else {
        color *= painted.rgb;
        let on = uv(t);
        if look.picture >= 0 {
            color *= textureSampleLevel(pictures[look.picture], picture_sampler, on, level).rgb;
        }
        if look.glows >= 0 {
            glow *= textureSampleLevel(pictures[look.glows], picture_sampler, on, level).rgb;
        }
    }
    hit.t = found.t;
    hit.at = from_ + way * found.t;
    hit.normal = select(n, -n, dot(n, way) > 0.0);
    hit.color = color;
    hit.glow = glow;
    hit.bare = look.picture < 0 && luminance(look.color.rgb) < 0.001;
    hit.there = true;
    return hit;
}

// What one lamp sends to a point, without anything in between.
fn sends(l: Lamp, at: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if l.range == 0.0 {
        return l.color * max(dot(n, l.at), 0.0);
    }
    let to = l.at - at;
    let d2 = dot(to, to);
    let f = d2 / (l.range * l.range);
    let s = saturate(1.0 - f * f);
    return l.color * (s * s / max(d2, 0.02)) * max(dot(n, to) * inverseSqrt(max(d2, 1e-6)), 0.0);
}

// The light one sees a point in. Of all the lamps that reach it one is asked whether it really does, the likelier
// the brighter it is.
fn seen(hit: Hit, luck: f32, glow: f32) -> vec3<f32> {
    var u = luck;
    var sum = 0.0;
    var best = vec3(0.0);
    var weight = 0.0;
    var which = 0u;
    for (var i = 0u; i < air.lamps; i++) {
        let c = sends(lamps[i], hit.at, hit.normal);
        let w = luminance(c);
        if w <= 0.0 {
            continue;
        }
        sum += w;
        let share = w / sum;
        if u < share {
            u = u / share;
            best = c;
            weight = w;
            which = i;
        } else {
            u = (u - share) / max(1.0 - share, 1e-4);
        }
    }
    var light = vec3(0.0);
    if weight > 0.0 {
        let l = lamps[which];
        light = best * sum / weight;
        if l.shadow > 0.0 {
            let to = select(l.at - hit.at, l.at, l.range == 0.0);
            let far = select(length(to), 200.0, l.range == 0.0);
            // Not all the way: lamps hang inside the thing that glows.
            if blocked(hit.at + hit.normal * 0.004, normalize(to), max(far - 0.22, 0.01)) {
                light = vec3(0.0);
            }
        }
    }
    let around = textureSampleLevel(sky, picture_sampler, hit.normal * vec3(1.0, 1.0, -1.0), 5.0).rgb * air.sky + air.ambient;
    return hit.glow * select(glow, 1.0, hit.bare) + hit.color * (light / PI + around * 0.7) * view.exposure;
}

fn calm(c: vec3<f32>, most: f32) -> vec3<f32> {
    return c * min(1.0, most / max(luminance(c), 1e-4));
}

// Two ways at right angles to `n`.
fn across(n: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return mat3x3(vec3(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3(b, s + n.y * n.y * a, -n.y), n);
}

// One of the tiny mirrors a surface this rough is made of, as `v` sees them (Dupuy and Benyoub 2023).
fn facet(v: vec3<f32>, a: f32, u: vec2<f32>) -> vec3<f32> {
    let s = normalize(vec3(v.xy * a, v.z));
    let phi = 2.0 * PI * u.x;
    let z = (1.0 - u.y) * (1.0 + s.z) - s.z;
    let r = sqrt(saturate(1.0 - z * z));
    let h = vec3(r * cos(phi), r * sin(phi), z) + s;
    return normalize(vec3(h.xy * a, max(h.z, 1e-4)));
}

@compute @workgroup_size(8, 8)
fn trace(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<u32>(view.main_pass_viewport.zw);
    let half_size = (size + 1u) / 2u;
    if any(id.xy >= half_size) {
        return;
    }
    // One of four points, another one each time.
    let turn = air.frame % 4u;
    let p = min(id.xy * 2u + vec2((turn ^ (turn >> 1u)) & 1u, turn >> 1u), size - 1u);
    let z = textureLoad(depth, p, 0);
    if z <= 0.0 {
        textureStore(out_soft, id.xy, vec4(0.0, 0.0, 0.0, 1.0));
        textureStore(out_sharp, id.xy, vec4(0.0));
        textureStore(out_shape, id.xy, vec4(0u));
        return;
    }
    let ndc = vec2(2.0, -2.0) * (vec2<f32>(p) + 0.5) / vec2<f32>(size) + vec2(-1.0, 1.0);
    let w = view.world_from_clip * vec4(ndc, z, 1.0);
    let at = w.xyz / w.w;
    let shape = textureLoad(normals, p, 0);
    let n = normalize(shape.xyz * 2.0 - 1.0);
    let v = normalize(view.world_position - at);
    let away = distance(view.world_position, at);
    // The depth is only so exact, so start a little above it.
    let start = at + (n + v) * (0.0015 + away * 0.0004);

    let axes = across(n);
    var soft = vec4(0.0);
    for (var i = 0u; i < RAYS; i++) {
        let u = spread(id.xy, 0u, air.frame * RAYS + i);
        let r = sqrt(u.x);
        let phi = 2.0 * PI * u.y;
        let way = normalize(axes * vec3(r * cos(phi), r * sin(phi), sqrt(max(1.0 - u.x, 0.0))));
        let hit = follow(start, way, 40.0, 5.0);
        if hit.there {
            // What glows has a lamp in it that lights things already.
            soft += vec4(calm(seen(hit, u.z, 0.15), MOST_SOFT), saturate(hit.t / air.reach));
        } else {
            soft.a += 1.0;
        }
    }
    soft /= f32(RAYS);

    var sharp = vec4(0.0);
    var far = 0.0;
    let rough = 0.08 + shape.a * 0.66;
    if shape.a < 0.99 {
        let u = spread(id.xy, 1u, air.frame);
        let own = transpose(axes) * v;
        let h = axes * facet(vec3(own.xy, max(own.z, 0.02)), rough * rough, u.xy);
        let mirrored = reflect(-v, h);
        if dot(mirrored, n) > 0.0 {
            let hit = follow(start, mirrored, 60.0, 1.0 + rough * 5.0);
            far = 60.0;
            if hit.there {
                far = hit.t;
                sharp = vec4(calm(seen(hit, u.z, 1.0), MOST), 1.0);
            }
        }
    }
    textureStore(out_soft, id.xy, soft);
    textureStore(out_sharp, id.xy, sharp);
    let ahead = (view.clip_from_world * vec4(at, 1.0)).w;
    textureStore(out_shape, id.xy, vec4(pack2x16snorm(fold(n)), bitcast<u32>(ahead), bitcast<u32>(far), bitcast<u32>(select(rough, 1.0, shape.a > 0.99))));
}
