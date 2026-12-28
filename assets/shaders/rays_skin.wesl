// Puts the corners of whoever has bones where they are in the world now, for `rays.wesl`.

struct Vert {
    at: vec3<f32>,
    normal: u32,
    uv: vec2<f32>,
    color: u32,
    unused: u32,
}

struct Job {
    from_: u32,
    // Where the bones each corner hangs on are written down.
    hangs: u32,
    to: u32,
    many: u32,
    // The first of its bones.
    bones: u32,
    unused: vec3<u32>,
}

@group(0) @binding(0) var<storage> still: array<Vert>;
// Four bones, then how much of each.
@group(0) @binding(1) var<storage> hang: array<vec4<u32>>;
@group(0) @binding(2) var<storage> bones: array<mat4x4<f32>>;
@group(0) @binding(3) var<storage, read_write> moving: array<Vert>;
@group(0) @binding(4) var<uniform> job: Job;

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

@compute @workgroup_size(64)
fn skin(@builtin(global_invocation_id) id: vec3<u32>) {
    // Rows of 1024 groups: there is a limit to how many go side by side.
    let i = id.x + id.y * 65536u;
    if i >= job.many {
        return;
    }
    var v = still[job.from_ + i];
    let h = hang[job.hangs + i];
    let which = vec4(h.x & 0xFFFFu, h.x >> 16u, h.y & 0xFFFFu, h.y >> 16u) + job.bones;
    let much = vec4(unpack2x16unorm(h.z), unpack2x16unorm(h.w));
    let m = bones[which.x] * much.x + bones[which.y] * much.y + bones[which.z] * much.z + bones[which.w] * much.w;
    v.at = (m * vec4(v.at, 1.0)).xyz;
    v.normal = pack2x16snorm(fold(normalize((m * vec4(unfold(unpack2x16snorm(v.normal)), 0.0)).xyz)));
    moving[job.to + i] = v;
}
