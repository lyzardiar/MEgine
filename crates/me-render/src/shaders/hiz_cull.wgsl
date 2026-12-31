// Conservative Hi-Z occlusion culling against the previous frame's max-reduce R32Float pyramid.
// Writes instance_count = 0 into DrawIndexedIndirectArgs (5 u32 stride) for occluded instances
// and accumulates culled/tested counters into stats[0..2].

struct CullParams {
    prev_view_proj: mat4x4<f32>,
    depth_size: vec2<u32>,
    hiz_size: vec2<u32>,
    candidate_count: u32,
    mip_count: u32,
    depth_bias: f32,
    pad: u32,
};

struct CullCandidate {
    aabb_min: vec3<f32>,
    arg_index: u32,
    aabb_max: vec3<f32>,
    instance_count: u32,
};

@group(0) @binding(0) var hiz_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: CullParams;
@group(0) @binding(2) var<storage, read> candidates: array<CullCandidate>;
@group(0) @binding(3) var<storage, read_write> indirect_args: array<u32>;
@group(0) @binding(4) var<storage, read_write> stats: array<atomic<u32>>;

fn clip_is_valid(c: vec4<f32>) -> bool {
    return c.w > 0.0001
        && c.w < 1e30
        && c.x > -1e30 && c.x < 1e30
        && c.y > -1e30 && c.y < 1e30
        && c.z > -1e30 && c.z < 1e30;
}

@compute @workgroup_size(64, 1, 1)
fn cs_hiz_cull(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.candidate_count) {
        return;
    }
    let cand = candidates[gid.x];
    let arg_instance_slot = cand.arg_index * 5u + 1u;
    atomicAdd(&stats[1], 1u);

    var min_uv = vec2<f32>(1e30, 1e30);
    var max_uv = vec2<f32>(-1e30, -1e30);
    var min_z = 1e30;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let corner = vec3<f32>(
            select(cand.aabb_min.x, cand.aabb_max.x, (i & 1u) != 0u),
            select(cand.aabb_min.y, cand.aabb_max.y, (i & 2u) != 0u),
            select(cand.aabb_min.z, cand.aabb_max.z, (i & 4u) != 0u),
        );
        let clip = params.prev_view_proj * vec4<f32>(corner, 1.0);
        if (!clip_is_valid(clip)) {
            indirect_args[arg_instance_slot] = cand.instance_count;
            return;
        }
        let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        min_uv = min(min_uv, uv);
        max_uv = max(max_uv, uv);
        min_z = min(min_z, ndc.z);
    }

    // Keep objects crossing near/far planes or completely outside the previous viewport visible.
    if (min_z <= 0.0 || min_z >= 1.0 - params.depth_bias
        || max_uv.x <= 0.0 || min_uv.x >= 1.0
        || max_uv.y <= 0.0 || min_uv.y >= 1.0) {
        indirect_args[arg_instance_slot] = cand.instance_count;
        return;
    }

    let cmin = clamp(min_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let cmax = clamp(max_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let dw = f32(params.depth_size.x);
    let dh = f32(params.depth_size.y);
    let dmax_x = i32(params.depth_size.x) - 1;
    let dmax_y = i32(params.depth_size.y) - 1;
    // Expand by one full depth pixel to stay conservative around MSAA min-depth silhouettes.
    let dpx0 = u32(clamp(i32(floor(cmin.x * dw)) - 1, 0, dmax_x));
    let dpx1 = u32(clamp(i32(floor(cmax.x * dw)) + 1, 0, dmax_x));
    let dpy0 = u32(clamp(i32(floor(cmin.y * dh)) - 1, 0, dmax_y));
    let dpy1 = u32(clamp(i32(floor(cmax.y * dh)) + 1, 0, dmax_y));

    let px0 = min(dpx0 >> 1u, params.hiz_size.x - 1u);
    let px1 = min(dpx1 >> 1u, params.hiz_size.x - 1u);
    let py0 = min(dpy0 >> 1u, params.hiz_size.y - 1u);
    let py1 = min(dpy1 >> 1u, params.hiz_size.y - 1u);

    let max_mip = params.mip_count - 1u;
    let span = max(px1 - px0, py1 - py0);
    var level = 0u;
    if (span > 1u) {
        level = min(max_mip, firstLeadingBit(span));
    }
    var occ_max = 1.0;
    loop {
        let mw = max(1u, params.hiz_size.x >> level);
        let mh = max(1u, params.hiz_size.y >> level);
        let lx0 = min(px0 >> level, mw - 1u);
        let lx1 = min(px1 >> level, mw - 1u);
        let ly0 = min(py0 >> level, mh - 1u);
        let ly1 = min(py1 >> level, mh - 1u);
        if ((lx1 - lx0 <= 1u && ly1 - ly0 <= 1u) || level >= max_mip) {
            let d00 = textureLoad(hiz_tex, vec2<i32>(i32(lx0), i32(ly0)), i32(level)).r;
            let d10 = textureLoad(hiz_tex, vec2<i32>(i32(lx1), i32(ly0)), i32(level)).r;
            let d01 = textureLoad(hiz_tex, vec2<i32>(i32(lx0), i32(ly1)), i32(level)).r;
            let d11 = textureLoad(hiz_tex, vec2<i32>(i32(lx1), i32(ly1)), i32(level)).r;
            occ_max = max(max(d00, d10), max(d01, d11));
            break;
        }
        level = level + 1u;
    }

    if (min_z > occ_max + params.depth_bias) {
        indirect_args[arg_instance_slot] = 0u;
        atomicAdd(&stats[0], 1u);
    } else {
        indirect_args[arg_instance_slot] = cand.instance_count;
    }
}
