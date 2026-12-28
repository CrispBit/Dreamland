// Makes a picture out of what `rays.wesl` found with a ray or two for each point: first with the pictures
// before this one, then with the points around that lie on the same surface.

import bevy_render::view::View;

struct Air {
    ambient: vec3<f32>,
    lamps: u32,
    sky: f32,
    frame: u32,
    reach: f32,
    before: u32,
    share: f32,
    was_clip_from_world: mat4x4<f32>,
    was_world_from_clip: mat4x4<f32>,
}

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<uniform> air: Air;
@group(1) @binding(2) var depth: texture_depth_2d;
@group(1) @binding(3) var normals: texture_2d<f32>;
@group(1) @binding(4) var motion: texture_2d<f32>;

// Light from all round, and how open it is there.
@group(2) @binding(0) var soft: texture_2d<f32>;
// What it mirrors, and how much of that is not just the sky.
@group(2) @binding(1) var sharp: texture_2d<f32>;
// Which way it faces, how far ahead it is, how many pictures are in it (at first: how far the mirrored thing is),
// and how rough it is.
@group(2) @binding(2) var shape: texture_2d<u32>;
@group(2) @binding(3) var was_soft: texture_2d<f32>;
@group(2) @binding(4) var was_sharp: texture_2d<f32>;
@group(2) @binding(5) var was_shape: texture_2d<u32>;
@group(2) @binding(6) var out_soft: texture_storage_2d<rgba16float, write>;
@group(2) @binding(7) var out_sharp: texture_storage_2d<rgba16float, write>;
@group(2) @binding(8) var out_shape: texture_storage_2d<rgba32uint, write>;
struct Step { wide: i32, last: i32, unused: vec2<i32> }
@group(2) @binding(9) var<uniform> how: Step;

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

fn unfold(p: vec2<f32>) -> vec3<f32> {
    var n = vec3(p, 1.0 - abs(p.x) - abs(p.y));
    let t = max(-n.z, 0.0);
    n.x -= select(-t, t, n.x >= 0.0);
    n.y -= select(-t, t, n.y >= 0.0);
    return normalize(n);
}

fn full() -> vec2<f32> {
    return view.main_pass_viewport.zw;
}

fn small() -> vec2<i32> {
    return (vec2<i32>(full()) + 1) / 2;
}

// The point in the world at a place in the picture, so far ahead.
fn place(uv: vec2<f32>, ahead: f32, world_from_clip: mat4x4<f32>, near: f32) -> vec3<f32> {
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let w = world_from_clip * vec4(ndc, near / ahead, 1.0);
    return w.xyz / w.w;
}

struct Before {
    soft: vec4<f32>,
    sharp: vec4<f32>,
    many: f32,
    found: f32,
}

// What was at a place in the picture before, from those of the four points there that are the same surface.
fn before(uv: vec2<f32>, at: vec3<f32>, n: vec3<f32>, give: f32, near: f32) -> Before {
    var b: Before;
    if air.before == 0u || any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return b;
    }
    let size = small();
    let p = uv * full() * 0.5 - 0.5;
    let c = vec2<i32>(floor(p));
    let f = fract(p);
    for (var i = 0; i < 4; i++) {
        let o = vec2(i & 1, i >> 1u);
        let q = c + o;
        if any(q < vec2(0)) || any(q >= size) {
            continue;
        }
        let s = textureLoad(was_shape, q, 0);
        if s.y == 0u {
            continue;
        }
        let there = place((vec2<f32>(q) * 2.0 + 1.0) / full(), bitcast<f32>(s.y), air.was_world_from_clip, near);
        if abs(dot(there - at, n)) > give || dot(unfold(unpack2x16snorm(s.x)), n) < 0.8 {
            continue;
        }
        let k = mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y)) + 1e-3;
        b.soft += textureLoad(was_soft, q, 0) * k;
        b.sharp += textureLoad(was_sharp, q, 0) * k;
        b.many += bitcast<f32>(s.z) * k;
        b.found += k;
    }
    if b.found > 0.0 {
        b.soft /= b.found;
        b.sharp /= b.found;
        b.many /= b.found;
    }
    return b;
}

@compute @workgroup_size(8, 8)
fn blend(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = vec2<i32>(id.xy);
    if any(q >= small()) {
        return;
    }
    var now_soft = textureLoad(soft, q, 0);
    var now_sharp = textureLoad(sharp, q, 0);
    let s = textureLoad(shape, q, 0);
    if s.y == 0u {
        textureStore(out_soft, q, now_soft);
        textureStore(out_sharp, q, now_sharp);
        textureStore(out_shape, q, s);
        return;
    }
    let near = view.clip_from_view[3][2];
    let turn = i32(air.frame % 4u);
    let p = min(q * 2 + vec2((turn ^ (turn >> 1u)) & 1, turn >> 1u), vec2<i32>(full()) - 1);
    let uv = (vec2<f32>(p) + 0.5) / full();
    let n = unfold(unpack2x16snorm(s.x));
    let ahead = bitcast<f32>(s.y);
    let at = place(uv, ahead, view.world_from_clip, near);
    let moved = textureLoad(motion, p, 0).xy;

    // Something that moves by itself was not where it is now, so there it is enough that it is near.
    let clip = air.was_clip_from_world * vec4(at, 1.0);
    let stood = vec2(clip.x, -clip.y) / clip.w * 0.5 + 0.5;
    let own = length((uv - moved - stood) * full());
    let give = 0.015 + ahead * 0.006 + min(own * 0.05, 0.6);

    let b = before(uv - moved, at, n, give, near);
    let many = min(b.many + 1.0, 40.0);
    let blended = select(now_soft, mix(b.soft, now_soft, 1.0 / many), b.found > 0.0);

    // What is mirrored seems to be behind the surface, and moves across it as one walks past.
    var mirrored = now_sharp;
    let rough = bitcast<f32>(s.w);
    if rough < 0.99 {
        let far = bitcast<f32>(s.z);
        let v = normalize(at - view.world_position);
        let behind = air.was_clip_from_world * vec4(at + v * far * saturate(1.0 - rough * 1.6), 1.0);
        var r = b;
        if own < 1.0 {
            r = before(vec2(behind.x, -behind.y) / behind.w * 0.5 + 0.5, at, n, give, near);
        }
        if r.found > 0.0 {
            // Not brighter or darker than what is there now by much, or it would drag behind.
            var sum = vec4(0.0);
            var squares = vec4(0.0);
            for (var y = -2; y <= 2; y++) {
                for (var x = -2; x <= 2; x++) {
                    let c = textureLoad(sharp, clamp(q + vec2(x, y), vec2(0), small() - 1), 0);
                    sum += c;
                    squares += c * c;
                }
            }
            let mean = sum / 25.0;
            let wide = sqrt(max(squares / 25.0 - mean * mean, vec4(0.0))) * 1.5 + 0.004;
            mirrored = mix(clamp(r.sharp, mean - wide, mean + wide), now_sharp, 1.0 / min(r.many + 1.0, 24.0));
        }
    }
    textureStore(out_soft, q, blended);
    textureStore(out_sharp, q, mirrored);
    textureStore(out_shape, q, vec4(s.x, s.y, bitcast<u32>(select(1.0, many, b.found > 0.0)), s.w));
}

@compute @workgroup_size(8, 8)
fn smooth_out(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = vec2<i32>(id.xy);
    let size = small();
    if any(q >= size) {
        return;
    }
    let s = textureLoad(shape, q, 0);
    let a = textureLoad(soft, q, 0);
    let c = textureLoad(sharp, q, 0);
    if s.y == 0u {
        textureStore(out_soft, q, a);
        textureStore(out_sharp, q, c);
        return;
    }
    let near = view.clip_from_view[3][2];
    let n = unfold(unpack2x16snorm(s.x));
    let ahead = bitcast<f32>(s.y);
    let many = bitcast<f32>(s.z);
    let rough = bitcast<f32>(s.w);
    let at = place((vec2<f32>(q) * 2.0 + 1.0) / full(), ahead, view.world_from_clip, near);
    // The more pictures are in it already, the more of what differs is really there.
    let sure = saturate(many / 24.0);
    // A mirror is not blurred, and nothing else as far as its light is.
    let blurs = select(saturate((rough - 0.10) * 4.0 / f32(how.wide)), 0.0, rough > 0.99);
    let thick = 0.004 + ahead * 0.004 * f32(how.wide);
    var sum = a * 0.25;
    var all = 0.25;
    var sum_sharp = c * 0.25;
    var all_sharp = 0.25;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = q + vec2(x, y) * how.wide;
            if (x == 0 && y == 0) || any(o < vec2(0)) || any(o >= size) {
                continue;
            }
            let t = textureLoad(shape, o, 0);
            if t.y == 0u {
                continue;
            }
            let there = place((vec2<f32>(o) * 2.0 + 1.0) / full(), bitcast<f32>(t.y), view.world_from_clip, near);
            let facing = saturate(dot(unfold(unpack2x16snorm(t.x)), n));
            let off = abs(dot(there - at, n)) / thick;
            let k = select(0.0625, 0.125, x == 0 || y == 0) * pow(facing, 24.0) * exp(-off * off);
            let b = textureLoad(soft, o, 0);
            let w = k * exp(-abs(b.a - a.a) * mix(1.0, 9.0, sure));
            sum += b * w;
            all += w;
            let d = textureLoad(sharp, o, 0);
            let u = k * blurs * exp(-abs(luminance(d.rgb) - luminance(c.rgb)) * 4.0 * sure) * select(1.0, 0.0, bitcast<f32>(t.w) > 0.99);
            sum_sharp += d * u;
            all_sharp += u;
        }
    }
    textureStore(out_soft, q, sum / all);
    textureStore(out_sharp, q, sum_sharp / all_sharp);
}

// As large as the picture again. Above goes the light from all round, with how open it is first, and below what is
// mirrored: that is how `toon.wesl` reads it.
@compute @workgroup_size(8, 8)
fn enlarge(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    let size = vec2<i32>(full());
    if any(p >= size) {
        return;
    }
    let below = vec2(0, i32(textureDimensions(out_soft).y) / 2);
    let z = textureLoad(depth, p, 0);
    if z <= 0.0 {
        textureStore(out_soft, p, vec4(air.share, 0.0, 0.0, 0.0));
        textureStore(out_soft, p + below, vec4(0.0));
        return;
    }
    let near = view.clip_from_view[3][2];
    let at = place((vec2<f32>(p) + 0.5) / full(), near / z, view.world_from_clip, near);
    let n = normalize(textureLoad(normals, p, 0).xyz * 2.0 - 1.0);
    let half_way = (vec2<f32>(p) + 0.5) * 0.5 - 0.5;
    let c = vec2<i32>(floor(half_way));
    let f = fract(half_way);
    var sum = vec4(0.0);
    var sum_sharp = vec4(0.0);
    var all = 0.0;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let q = clamp(c + vec2(x, y), vec2(0), small() - 1);
            let s = textureLoad(shape, q, 0);
            if s.y == 0u {
                continue;
            }
            let there = place((vec2<f32>(q) * 2.0 + 1.0) / full(), bitcast<f32>(s.y), view.world_from_clip, near);
            let off = abs(dot(there - at, n)) / (0.004 + near / z * 0.006);
            let facing = saturate(dot(unfold(unpack2x16snorm(s.x)), n));
            let k = mix(1.0 - f.x, f.x, f32(x)) * mix(1.0 - f.y, f.y, f32(y)) * (pow(facing, 16.0) * exp(-off * off) + 1e-4) + 1e-6;
            sum += textureLoad(soft, q, 0) * k;
            sum_sharp += textureLoad(sharp, q, 0) * k;
            all += k;
        }
    }
    if all <= 0.0 {
        textureStore(out_soft, p, vec4(air.share, 0.0, 0.0, 0.0));
        textureStore(out_soft, p + below, vec4(0.0));
        return;
    }
    textureStore(out_soft, p, (sum / all).wxyz * vec4(air.share, 1.0, 1.0, 1.0));
    textureStore(out_soft, p + below, (sum_sharp / all).wxyz);
}
