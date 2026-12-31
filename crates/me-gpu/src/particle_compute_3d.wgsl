// Session-local 3D particle compute shader.
// Reuses the 2D ping-pong / 64-lane prefix-sum compaction / indirect draw architecture,
// extended with vec3 kinematics, Sphere/Box/Point shapes, cone spread, camera-facing
// billboard projection, 6-plane clip frustum culling, and exact 124-byte (31 u32) Instance output.

struct State {
    pos: vec3<f32>,
    start_size: f32,
    vel: vec3<f32>,
    age: u32,
    accel: vec3<f32>,
    life: u32,
    ordinal: vec2<u32>,
    pad: vec2<u32>,
}

struct GradientKey { rgba: vec4<f32>, time: vec4<f32> }

struct Emitter {
    range: vec4<u32>,          // slot, base particle, capacity, base block
    request: vec4<u32>,        // count, ordinal lo, ordinal hi, CPU demand before
    config: vec4<u32>,         // seed, shape (0=Point,1=Sphere,2=Box), world_space, unused
    keys: vec4<u32>,           // size_key_count, gradient_key_count, has_corrections, fixed_life_ticks
    shape_params: vec4<f32>,   // radius or half_extents.xyz, cone_height
    direction: vec4<f32>,      // unit emission axis.xyz, unused
    cone_x: vec4<f32>,         // orthonormal basis x.xyz, unused
    cone_y: vec4<f32>,         // orthonormal basis y.xyz, unused
    gravity: vec4<f32>,        // acceleration.xyz, unused
    speed_life: vec4<f32>,     // speed_min, speed_max, life_min_ticks, life_span_ticks
    size_pad: vec4<f32>,       // start_size_min, start_size_max, unused, unused
    world_0: vec4<f32>,
    world_1: vec4<f32>,
    world_2: vec4<f32>,
    world_3: vec4<f32>,
    uv_rect: vec4<f32>,
    uv_clamp: vec4<f32>,
    nearest: vec4<u32>,        // px_x, px_y, is_nearest, unused
    size_keys: array<vec2<f32>, 16>,
    gradient: array<GradientKey, 16>,
}

struct Counts {
    requested: vec2<u32>,
    spawned: vec2<u32>,
    expired: vec2<u32>,
    first_ordinal: vec2<u32>,
    last_ordinal: vec2<u32>,
    count: vec2<u32>, // alive, visible
}

struct Work {
    args: array<vec4<u32>, 256>,
    stats: array<Counts, 256>,
    blocks: array<vec2<u32>, 4352>, // local total, exclusive offset
    ranks: array<u32>,              // zero means filtered; live ranks are one-based
}

struct Input {
    header: vec4<u32>,       // emitter_count, total_blocks, cpu_survivors, dt_bits_or_first_instance
    view_proj_0: vec4<f32>,
    view_proj_1: vec4<f32>,
    view_proj_2: vec4<f32>,
    view_proj_3: vec4<f32>,
    cam_right_clip: vec4<f32>,
    cam_down_clip: vec4<f32>,
    emitters: array<Emitter, 256>,
    corrected_lifetimes: array<u32>,
}

@group(0) @binding(0) var<storage, read> inputs: Input;
@group(0) @binding(1) var<storage, read_write> ping: array<State>;
@group(0) @binding(2) var<storage, read_write> pong: array<State>;
@group(0) @binding(3) var<storage, read_write> work: Work;
// Raw 31-u32 (124-byte) records matching me-render particle_3d_frame::gpu::Instance.
@group(0) @binding(4) var<storage, read_write> instances: array<u32>;

const TAU: f32 = 6.283185307179586;
const INSTANCE_WORDS: u32 = 31u;
const MAX_PARTICLES: u32 = 262144u;

var<workgroup> scan: array<u32, 64>;

fn block_index(group: vec3<u32>) -> u32 {
    let blocks = inputs.header.y;
    let rows = (blocks + 4095u) / 4096u;
    return group.x + group.y * ((blocks + rows - 1u) / rows);
}

fn block_owner(block: u32) -> u32 {
    var lo = 0u;
    var hi = inputs.header.x;
    while (lo + 1u < hi) {
        let mid = (lo + hi) / 2u;
        if (inputs.emitters[mid].range.w <= block) { lo = mid; } else { hi = mid; }
    }
    return lo;
}

fn exclusive_scan(lane: u32, flag: u32) -> u32 {
    scan[lane] = flag;
    workgroupBarrier();
    for (var stride = 1u; stride < 64u; stride *= 2u) {
        let i = (lane + 1u) * 2u * stride - 1u;
        if (i < 64u) { scan[i] += scan[i - stride]; }
        workgroupBarrier();
    }
    if (lane == 0u) { scan[63] = 0u; }
    workgroupBarrier();
    for (var stride = 32u; stride > 0u; stride /= 2u) {
        let i = (lane + 1u) * 2u * stride - 1u;
        if (i < 64u) {
            let left = scan[i - stride];
            scan[i - stride] = scan[i];
            scan[i] += left;
        }
        workgroupBarrier();
    }
    return scan[lane];
}

fn count_blocks(cap: u32) -> u32 { return (cap + 63u) / 64u; }

fn total(range: vec4<u32>) -> u32 {
    let last = work.blocks[range.w + count_blocks(range.z) - 1u];
    return last.x + last.y;
}

fn finite3(p: vec3<f32>) -> bool { return all(abs(p) <= vec3<f32>(3.402823466e38)); }
fn finite4(p: vec4<f32>) -> bool { return all(abs(p) <= vec4<f32>(3.402823466e38)); }

fn transform_point(e: u32, p: vec3<f32>) -> vec3<f32> {
    let em = inputs.emitters[e];
    return (em.world_0 * p.x + em.world_1 * p.y + em.world_2 * p.z + em.world_3).xyz;
}

fn center_at(e: u32, particle: State) -> vec3<f32> {
    if (inputs.emitters[e].config.z != 0u) { return particle.pos; }
    return transform_point(e, particle.pos);
}

fn size_at(e: u32, t: f32) -> f32 {
    let n = inputs.emitters[e].keys.x;
    if (n == 0u) { return 1.0; }
    var a = inputs.emitters[e].size_keys[0];
    if (t <= a.x) { return a.y; }
    for (var i = 1u; i < n; i++) {
        let b = inputs.emitters[e].size_keys[i];
        if (t < b.x) { return a.y + (b.y - a.y) * ((t - a.x) / (b.x - a.x)); }
        a = b;
    }
    return a.y;
}

fn color_at(e: u32, t: f32) -> vec4<f32> {
    let n = inputs.emitters[e].keys.y;
    if (n == 0u) { return vec4<f32>(1.0); }
    var a = inputs.emitters[e].gradient[0];
    if (t <= a.time.x) { return a.rgba; }
    for (var i = 1u; i < n; i++) {
        let b = inputs.emitters[e].gradient[i];
        if (t < b.time.x) { return a.rgba + (b.rgba - a.rgba) * ((t - a.time.x) / (b.time.x - a.time.x)); }
        a = b;
    }
    return a.rgba;
}

fn valid_state(e: u32, particle: State) -> bool {
    return finite3(center_at(e, particle)) && finite3(particle.vel) && finite3(particle.accel);
}

@compute @workgroup_size(64)
fn cs_age_and_integrate(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let block = block_index(group);
    let valid_block = block < inputs.header.y;
    var alive = 0u;
    var address = 0u;
    var in_range = false;
    if (valid_block) {
        let e = block_owner(block);
        let range = inputs.emitters[e].range;
        let index = (block - range.w) * 64u + lane;
        address = range.y + index;
        in_range = index < range.z;
        if (in_range && index < work.stats[range.x].count.x) {
            var particle = ping[address];
            particle.age++;
            if (particle.age < particle.life) {
                let dt = bitcast<f32>(inputs.header.w);
                let delta_v = particle.accel * dt;
                let delta = particle.vel * dt + delta_v * (0.5 * dt);
                particle.pos += delta;
                particle.vel += delta_v;
                if (valid_state(e, particle)) {
                    ping[address] = particle;
                    alive = 1u;
                }
            }
        }
    }
    let rank = exclusive_scan(lane, alive);
    if (in_range) { work.ranks[address] = select(0u, rank + 1u, alive != 0u); }
    if (valid_block && lane == 63u) { work.blocks[block].x = rank + alive; }
}

@compute @workgroup_size(1)
fn cs_scan_blocks(@builtin(workgroup_id) group: vec3<u32>) {
    let range = inputs.emitters[group.x].range;
    var offset = 0u;
    for (var i = range.w; i < range.w + count_blocks(range.z); i++) {
        work.blocks[i].y = offset;
        offset += work.blocks[i].x;
    }
}

@compute @workgroup_size(64)
fn cs_compact_survivors(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let block = block_index(group);
    if (block >= inputs.header.y) { return; }
    let range = inputs.emitters[block_owner(block)].range;
    let index = (block - range.w) * 64u + lane;
    if (index >= range.z) { return; }
    let address = range.y + index;
    let rank = work.ranks[address];
    if (rank != 0u) { pong[range.y + work.blocks[block].y + rank - 1u] = ping[address]; }
}

fn add_counter(value: vec2<u32>, amount: u32) -> vec2<u32> {
    let lo = value.x + amount;
    return vec2<u32>(lo, value.y + u32(lo < value.x));
}

fn may_overflow_birth(e: u32) -> bool {
    let em = inputs.emitters[e];
    return any(abs(em.world_0) > vec4<f32>(1.0e33))
        || any(abs(em.world_1) > vec4<f32>(1.0e33))
        || any(abs(em.world_2) > vec4<f32>(1.0e33))
        || any(abs(em.world_3.xyz) > vec3<f32>(1.0e37));
}

fn random(seed: u32, ordinal: vec2<u32>, slot: u32) -> f32 {
    let x = seed ^ (ordinal.x * 0x9e3779b9u) ^ (ordinal.y * 0x85ebca6bu) ^ ((slot + 1u) * 0xc2b2ae35u);
    let s = x * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) * (1.0 / 16777216.0);
}

fn spawn(e: u32, k: u32) -> State {
    let em = inputs.emitters[e];
    let ordinal = add_counter(em.request.yz, k);
    let seed = em.config.x;
    var offset = vec3<f32>(0.0);
    if (em.config.y == 1u) {
        let u0 = random(seed, ordinal, 0u);
        let r = em.shape_params.x * select(0.0, pow(u0, 1.0 / 3.0), u0 > 0.0);
        let z = 2.0 * random(seed, ordinal, 1u) - 1.0;
        let xy = r * sqrt(max(0.0, 1.0 - z * z));
        let phi = TAU * random(seed, ordinal, 2u);
        offset = vec3<f32>(xy * cos(phi), xy * sin(phi), r * z);
    } else if (em.config.y == 2u) {
        let sample = vec3<f32>(
            2.0 * random(seed, ordinal, 0u) - 1.0,
            2.0 * random(seed, ordinal, 1u) - 1.0,
            2.0 * random(seed, ordinal, 2u) - 1.0,
        );
        offset = em.shape_params.xyz * sample;
    }
    var pos = offset;
    if (em.config.z != 0u) { pos = transform_point(e, offset); }
    let speed = em.speed_life.x + (em.speed_life.y - em.speed_life.x) * random(seed, ordinal, 3u);
    var dir = em.direction.xyz;
    let cone_height = em.shape_params.w;
    if (cone_height > 0.0) {
        let h = cone_height * random(seed, ordinal, 6u);
        let angle = TAU * random(seed, ordinal, 7u);
        dir = dir * (1.0 - h) + (em.cone_x.xyz * cos(angle) + em.cone_y.xyz * sin(angle)) * sqrt(max(0.0, h * (2.0 - h)));
    }
    var life = em.keys.w;
    if (life == 0u) {
        let ticks = em.speed_life.z + em.speed_life.w * random(seed, ordinal, 4u);
        life = max(1u, u32(floor(ticks)) + u32(fract(ticks) >= 0.5));
        if (em.keys.z != 0u) {
            let corrected = inputs.corrected_lifetimes[em.range.y + k];
            life = select(life, corrected, corrected != 0u);
        }
    }
    let start_size = em.size_pad.x + (em.size_pad.y - em.size_pad.x) * random(seed, ordinal, 5u);
    return State(pos, start_size, dir * speed, 0u, em.gravity.xyz, life, ordinal, vec2<u32>(0u));
}

@compute @workgroup_size(1)
fn cs_budget_and_spawn() {
    var occupied = min(inputs.header.z, MAX_PARTICLES);
    for (var e = 0u; e < inputs.header.x; e++) {
        occupied += total(inputs.emitters[e].range);
    }
    var free = MAX_PARTICLES - min(MAX_PARTICLES, occupied);
    for (var e = 0u; e < inputs.header.x; e++) {
        let range = inputs.emitters[e].range;
        let request = inputs.emitters[e].request;
        free -= min(free, request.w);
        let survivors = total(range);
        let spawned = min(min(request.x, range.z - survivors), free);
        var retained = spawned;
        if (may_overflow_birth(e)) {
            retained = 0u;
            for (var k = 0u; k < spawned; k++) {
                let particle = spawn(e, k);
                if (valid_state(e, particle)) {
                    pong[range.y + survivors + retained] = particle;
                    retained++;
                }
            }
        }
        free -= retained;
        var counts = work.stats[range.x];
        counts.expired = add_counter(counts.expired, counts.count.x - survivors);
        counts.requested = add_counter(counts.requested, request.x);
        counts.spawned = add_counter(counts.spawned, spawned);
        counts.count = vec2<u32>(survivors + retained, 0u);
        work.stats[range.x] = counts;
    }
}

@compute @workgroup_size(64)
fn cs_spawn(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let block = block_index(group);
    if (block >= inputs.header.y) { return; }
    let e = block_owner(block);
    if (may_overflow_birth(e)) { return; }
    let range = inputs.emitters[e].range;
    let index = (block - range.w) * 64u + lane;
    let survivors = total(range);
    if (index < work.stats[range.x].count.x - survivors) {
        pong[range.y + survivors + index] = spawn(e, index);
    }
}

struct ProjectedBillboard {
    origin: vec4<f32>,
    right: vec4<f32>,
    down: vec4<f32>,
    color: vec4<f32>,
    visible: bool,
}

fn plane_dot(plane: vec4<f32>, p: vec4<f32>) -> f32 { return dot(plane, p); }

fn intersects_clip(origin: vec4<f32>, right: vec4<f32>, down: vec4<f32>) -> bool {
    let c0 = origin;
    let c1 = origin + right;
    let c2 = origin + down;
    let c3 = origin + down + right;
    if (!finite4(c0) || !finite4(c1) || !finite4(c2) || !finite4(c3)) { return false; }
    let planes = array<vec4<f32>, 6>(
        vec4<f32>(1.0, 0.0, 0.0, 1.0),
        vec4<f32>(-1.0, 0.0, 0.0, 1.0),
        vec4<f32>(0.0, 1.0, 0.0, 1.0),
        vec4<f32>(0.0, -1.0, 0.0, 1.0),
        vec4<f32>(0.0, 0.0, 1.0, 0.0),
        vec4<f32>(0.0, 0.0, -1.0, 1.0),
    );
    var all_inside = true;
    for (var i = 0u; i < 6u; i++) {
        let p = planes[i];
        let d0 = plane_dot(p, c0);
        let d1 = plane_dot(p, c1);
        let d2 = plane_dot(p, c2);
        let d3 = plane_dot(p, c3);
        if (d0 < 0.0 && d1 < 0.0 && d2 < 0.0 && d3 < 0.0) { return false; }
        all_inside = all_inside && d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0;
    }
    if (all_inside && c0.w > 0.0 && c1.w > 0.0 && c2.w > 0.0 && c3.w > 0.0) {
        let ndc0 = c0.xy / c0.w;
        let ndc1 = c1.xy / c1.w;
        let ndc2 = c2.xy / c2.w;
        let e1 = ndc1 - ndc0;
        let e2 = ndc2 - ndc0;
        return (e1.x * e2.y - e1.y * e2.x) != 0.0;
    }
    return true;
}

fn project_billboard(e: u32, particle: State) -> ProjectedBillboard {
    let t = f32(particle.age) / f32(particle.life);
    let size = particle.start_size * size_at(e, t);
    let color = color_at(e, t);
    let center = center_at(e, particle);
    if (size <= 0.0 || color.a <= 0.0 || !finite3(center)) {
        return ProjectedBillboard(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), color, false);
    }
    let center_clip = inputs.view_proj_0 * center.x + inputs.view_proj_1 * center.y + inputs.view_proj_2 * center.z + inputs.view_proj_3;
    let right = inputs.cam_right_clip * size;
    let down = inputs.cam_down_clip * size;
    let origin = center_clip - (right + down) * 0.5;
    let visible = intersects_clip(origin, right, down);
    return ProjectedBillboard(origin, right, down, color, visible);
}

fn write_vec4(base: u32, v: vec4<f32>) {
    instances[base] = bitcast<u32>(v.x);
    instances[base + 1u] = bitcast<u32>(v.y);
    instances[base + 2u] = bitcast<u32>(v.z);
    instances[base + 3u] = bitcast<u32>(v.w);
}

@compute @workgroup_size(64)
fn cs_mark_visible(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let block = block_index(group);
    let valid_block = block < inputs.header.y;
    var visible = 0u;
    var address = 0u;
    var in_range = false;
    if (valid_block) {
        let e = block_owner(block);
        let range = inputs.emitters[e].range;
        let index = (block - range.w) * 64u + lane;
        address = range.y + index;
        in_range = index < range.z;
        if (in_range && index < work.stats[range.x].count.x) {
            visible = u32(project_billboard(e, ping[address]).visible);
        }
    }
    let rank = exclusive_scan(lane, visible);
    if (in_range) { work.ranks[address] = select(0u, rank + 1u, visible != 0u); }
    if (valid_block && lane == 63u) { work.blocks[block].x = rank + visible; }
}

@compute @workgroup_size(64)
fn cs_build_quads_and_indirect(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let block = block_index(group);
    if (block >= inputs.header.y) { return; }
    let e = block_owner(block);
    let em = inputs.emitters[e];
    let range = em.range;
    let index = (block - range.w) * 64u + lane;
    if (index >= range.z) { return; }
    let address = range.y + index;
    let rank = work.ranks[address];
    if (rank == 0u) { return; }
    let proj = project_billboard(e, ping[address]);
    let ordered = work.blocks[block].y + rank - 1u;
    let base = (range.y + ordered) * INSTANCE_WORDS;
    write_vec4(base, proj.origin);
    write_vec4(base + 4u, proj.right);
    write_vec4(base + 8u, proj.down);
    write_vec4(base + 12u, proj.color);
    write_vec4(base + 16u, em.uv_rect);
    write_vec4(base + 20u, em.uv_clamp);
    instances[base + 24u] = em.nearest.x;
    instances[base + 25u] = em.nearest.y;
    instances[base + 26u] = em.nearest.z;
    write_vec4(base + 27u, vec4<f32>(0.0));
}

@compute @workgroup_size(1)
fn cs_write_indirect(@builtin(workgroup_id) group: vec3<u32>) {
    let range = inputs.emitters[group.x].range;
    let alive = work.stats[range.x].count.x;
    let visible = total(range);
    work.stats[range.x].count.y = visible;
    if (alive > 0u) {
        work.stats[range.x].first_ordinal = ping[range.y].ordinal;
        work.stats[range.x].last_ordinal = ping[range.y + alive - 1u].ordinal;
    }
    work.args[range.x] = vec4<u32>(6u, visible, 0u, select(0u, range.y, inputs.header.w != 0u));
}
