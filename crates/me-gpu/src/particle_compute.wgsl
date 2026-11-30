// A slot's state range is dense and ascending by ordinal after each fixed step.
// Each 64-lane group emits local ranks. A second scan supplies particle-block offsets.
struct State {
    pos: vec2<f32>,
    vel: vec2<f32>,
    accel: vec2<f32>,
    birth_axis_x: vec2<f32>,
    birth_axis_y: vec2<f32>,
    start_rg: vec2<f32>,
    start_ba: vec2<f32>,
    age: u32,
    life: u32,
    ordinal: vec2<u32>,
    start_size: f32,
    birth_z: f32,
}

struct GradientKey { rgba: vec4<f32>, time: vec4<f32> }

struct Emitter {
    range: vec4<u32>,
    request: vec4<u32>,
    config: vec4<u32>,
    keys: vec4<u32>,
    shape_direction: vec4<f32>,
    motion: vec4<f32>,
    life_size: vec4<f32>,
    color: vec4<f32>,
    axes: vec4<f32>,
    origin: vec4<f32>,
    uv: vec4<f32>,
    uv_clamp: vec4<f32>,
    material: vec4<u32>,
    size_keys: array<vec2<f32>, 32>,
    gradient: array<GradientKey, 32>,
}

// One 96 B instance. Only the world XY plane requires edge vectors.
struct ParticleQuad {
    origin: vec4<f32>,
    axes: vec4<f32>,
    color: vec4<f32>,
    uv: vec4<f32>,
    uv_clamp: vec4<f32>,
    material: vec4<u32>,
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
    ranks: array<u32>, // zero means filtered; live ranks are one-based
}

struct Input {
    header: vec4<u32>,
    emitters: array<Emitter, 256>,
    corrected_lifetimes: array<u32>,
}

@group(0) @binding(0) var<storage, read> inputs: Input;
@group(0) @binding(1) var<storage, read_write> ping: array<State>;
@group(0) @binding(2) var<storage, read_write> pong: array<State>;
@group(0) @binding(3) var<storage, read_write> work: Work;
@group(0) @binding(4) var<storage, read_write> quads: array<ParticleQuad>;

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

fn finite(p: vec2<f32>) -> bool { return all(abs(p) <= vec2<f32>(3.402823466e38)); }
fn vector(axes: vec4<f32>, v: vec2<f32>) -> vec2<f32> { return axes.xy * v.x + axes.zw * v.y; }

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

fn center_at(e: u32, particle: State) -> vec3<f32> {
    if (inputs.emitters[e].config.z != 0u) { return vec3<f32>(particle.pos, particle.birth_z); }
    let origin = inputs.emitters[e].origin;
    return vec3<f32>(origin.xy + vector(inputs.emitters[e].axes, particle.pos), origin.z);
}

fn axes_at(e: u32, particle: State, size: f32) -> vec4<f32> {
    var axes = inputs.emitters[e].axes;
    if (inputs.emitters[e].config.z != 0u) { axes = vec4<f32>(particle.birth_axis_x, particle.birth_axis_y); }
    return axes * size;
}

fn valid_state(e: u32, particle: State) -> bool {
    let t = f32(particle.age) / f32(particle.life);
    let axes = axes_at(e, particle, particle.start_size * size_at(e, t));
    return finite(center_at(e, particle).xy) && finite(particle.vel) && finite(particle.accel) && finite(axes.xy) && finite(axes.zw);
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
                particle.vel += particle.accel * dt;
                particle.pos += particle.vel * dt;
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

// Validated author ranges make ordinary birth transforms safe. Extreme finite transforms
// can overflow individual newborns, so budget those emitters in order before parallel writes.
fn may_overflow_birth(e: u32) -> bool {
    return any(abs(inputs.emitters[e].axes) > vec4<f32>(1.0e33)) || any(abs(inputs.emitters[e].origin.xy) > vec2<f32>(1.0e37));
}

@compute @workgroup_size(1)
fn cs_budget_and_spawn() {
    var occupied = min(inputs.header.z, 262144u);
    for (var e = 0u; e < inputs.header.x; e++) {
        occupied += total(inputs.emitters[e].range);
    }
    var free = 262144u - min(262144u, occupied);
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

fn random(seed: u32, ordinal: vec2<u32>, slot: u32) -> f32 {
    let x = seed ^ (ordinal.x * 0x9e3779b9u) ^ (ordinal.y * 0x85ebca6bu) ^ ((slot + 1u) * 0xc2b2ae35u);
    let s = x * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) * (1.0 / 16777216.0);
}

fn spawn(e: u32, k: u32) -> State {
    let range = inputs.emitters[e].range;
    let request = inputs.emitters[e].request;
    let config = inputs.emitters[e].config;
    let keys = inputs.emitters[e].keys;
    let params = inputs.emitters[e].shape_direction;
    let motion = inputs.emitters[e].motion;
    let life_size = inputs.emitters[e].life_size;
    let tint = inputs.emitters[e].color;
    let basis = inputs.emitters[e].axes;
    let origin = inputs.emitters[e].origin;
    let ordinal = add_counter(request.yz, k);
    var pos = vec2<f32>(0.0);
    if (config.y == 1u) {
        pos = params.xy * (2.0 * vec2<f32>(random(config.x, ordinal, 0u), random(config.x, ordinal, 1u)) - 1.0);
    } else if (config.y == 2u) {
        let radii = params.xy * params.xy;
        let r = sqrt(radii.x + (radii.y - radii.x) * random(config.x, ordinal, 0u));
        let angle = 6.283185307179586 * random(config.x, ordinal, 1u);
        pos = r * vec2<f32>(cos(angle), sin(angle));
    }
    let degrees = params.z + params.w * random(config.x, ordinal, 2u);
    let theta = degrees * (3.141592653589793 / 180.0);
    let speed = motion.x + (motion.y - motion.x) * random(config.x, ordinal, 3u);
    var vel = speed * vec2<f32>(cos(theta), sin(theta));
    var accel = motion.zw;
    if (config.z != 0u) {
        pos = origin.xy + vector(basis, pos);
        vel = vector(basis, vel);
        accel = vector(basis, accel);
    }
    var life = keys.w;
    if (life == 0u) {
        let ticks = life_size.x + life_size.y * random(config.x, ordinal, 4u);
        life = max(1u, u32(floor(ticks)) + u32(fract(ticks) >= 0.5));
        if (keys.z != 0u) {
            let corrected = inputs.corrected_lifetimes[range.y + k];
            life = select(life, corrected, corrected != 0u);
        }
    }
    let size = life_size.z + (life_size.w - life_size.z) * random(config.x, ordinal, 5u);
    return State(pos, vel, accel, basis.xy, basis.zw, tint.rg, tint.ba, 0u, life, ordinal, size, origin.z);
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

fn particle_quad(e: u32, particle: State) -> ParticleQuad {
    let t = f32(particle.age) / f32(particle.life);
    let axes = axes_at(e, particle, particle.start_size * size_at(e, t));
    let center = center_at(e, particle);
    var tint = vec4<f32>(particle.start_rg, particle.start_ba) * color_at(e, t);
    let material = inputs.emitters[e].material;
    let top_left = center.xy + axes.zw * 0.5 - axes.xy * 0.5;
    // Match the existing CPU missing-sprite placeholder tint after visibility filtering.
    if ((material.x & 0xffu) == 3u && tint.a > 0.0) { tint = vec4<f32>(1.0); }
    if (!finite(center.xy) || !finite(axes.xy) || !finite(axes.zw)) { tint.a = 0.0; }
    return ParticleQuad(vec4<f32>(top_left, center.z, 0.0), vec4<f32>(axes.xy, -axes.zw), tint, inputs.emitters[e].uv, inputs.emitters[e].uv_clamp, material);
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
            let quad = particle_quad(e, ping[address]);
            visible = u32(quad.color.a > 0.0 && any(quad.axes.xy != vec2<f32>(0.0)) && any(quad.axes.zw != vec2<f32>(0.0)));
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
    let range = inputs.emitters[e].range;
    let index = (block - range.w) * 64u + lane;
    if (index >= range.z) { return; }
    let address = range.y + index;
    let rank = work.ranks[address];
    if (rank == 0u) { return; }
    let ordered = work.blocks[block].y + rank - 1u;
    let destination = select(ordered, total(range) - 1u - ordered, inputs.emitters[e].config.w != 0u);
    quads[range.y + destination] = particle_quad(e, ping[address]);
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
