// Clustered forward lighting compute culler (16x9x24 grid, fixed 64 lights/cluster stride).
// Zero atomic contention: each invocation owns one cluster slice exclusively.

const MAX_LIGHTS_PER_CLUSTER: u32 = 64u;

struct ClusterCullUniform {
    view: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    near_far: vec4<f32>, // x=near, y=far, z=unused, w=unused
    grid: vec4<u32>,     // x=gx, y=gy, z=gz, w=light_count
};

struct GpuLocalLight {
    pos_range: vec4<f32>,
    color_intensity: vec4<f32>,
    dir_scale: vec4<f32>,
    offset_shadow: vec4<f32>,
    layers: vec4<u32>,
};

@group(0) @binding(0) var<uniform> cull: ClusterCullUniform;
@group(0) @binding(1) var<storage, read> local_lights: array<GpuLocalLight>;
@group(0) @binding(2) var<storage, read_write> cluster_grid: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> cluster_indices: array<u32>;

fn corner_ray_view(ndc_x: f32, ndc_y: f32) -> vec3<f32> {
    let p = cull.inv_proj * vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    let r = p.xyz / max(abs(p.w), 1e-6) * select(1.0, -1.0, p.w < 0.0);
    let rz = min(r.z, -1e-5);
    return r / (-rz);
}

@compute @workgroup_size(4, 3, 4)
fn cs_cluster_lights(@builtin(global_invocation_id) gid: vec3<u32>) {
    let gx = cull.grid.x;
    let gy = cull.grid.y;
    let gz = cull.grid.z;
    if (gid.x >= gx || gid.y >= gy || gid.z >= gz) {
        return;
    }

    let u0 = f32(gid.x) / f32(gx);
    let u1 = f32(gid.x + 1u) / f32(gx);
    let v0 = f32(gid.y) / f32(gy);
    let v1 = f32(gid.y + 1u) / f32(gy);
    // Match WGSL @builtin(position).y top-down screen convention against RH DirectX NDC Y up.
    let ndc_x0 = u0 * 2.0 - 1.0;
    let ndc_x1 = u1 * 2.0 - 1.0;
    let ndc_y_min = 1.0 - v1 * 2.0;
    let ndc_y_max = 1.0 - v0 * 2.0;

    let near = max(cull.near_far.x, 1e-4);
    let far = max(cull.near_far.y, near * 1.01);
    let ratio = far / near;
    let z_near = near * pow(ratio, f32(gid.z) / f32(gz));
    let z_far = near * pow(ratio, f32(gid.z + 1u) / f32(gz));

    let r00 = corner_ray_view(ndc_x0, ndc_y_min);
    let r10 = corner_ray_view(ndc_x1, ndc_y_min);
    let r01 = corner_ray_view(ndc_x0, ndc_y_max);
    let r11 = corner_ray_view(ndc_x1, ndc_y_max);

    let p00n = r00 * z_near;
    let p10n = r10 * z_near;
    let p01n = r01 * z_near;
    let p11n = r11 * z_near;
    let p00f = r00 * z_far;
    let p10f = r10 * z_far;
    let p01f = r01 * z_far;
    let p11f = r11 * z_far;

    let aabb_min = vec3<f32>(
        min(min(min(p00n.x, p10n.x), min(p01n.x, p11n.x)), min(min(p00f.x, p10f.x), min(p01f.x, p11f.x))),
        min(min(min(p00n.y, p10n.y), min(p01n.y, p11n.y)), min(min(p00f.y, p10f.y), min(p01f.y, p11f.y))),
        -z_far,
    );
    let aabb_max = vec3<f32>(
        max(max(max(p00n.x, p10n.x), max(p01n.x, p11n.x)), max(max(p00f.x, p10f.x), max(p01f.x, p11f.x))),
        max(max(max(p00n.y, p10n.y), max(p01n.y, p11n.y)), max(max(p00f.y, p10f.y), max(p01f.y, p11f.y))),
        -z_near,
    );

    let cluster_idx = (gid.z * gy + gid.y) * gx + gid.x;
    let base_offset = cluster_idx * MAX_LIGHTS_PER_CLUSTER;
    let light_count = cull.grid.w;
    var count = 0u;
    for (var i = 0u; i < light_count; i++) {
        let light = local_lights[i];
        let range = light.pos_range.w;
        if (range <= 0.0) {
            continue;
        }
        let pos_v = (cull.view * vec4<f32>(light.pos_range.xyz, 1.0)).xyz;
        let closest = clamp(pos_v, aabb_min, aabb_max);
        let diff = pos_v - closest;
        if (dot(diff, diff) <= range * range) {
            if (count < MAX_LIGHTS_PER_CLUSTER) {
                cluster_indices[base_offset + count] = i;
                count += 1u;
            }
        }
    }
    cluster_grid[cluster_idx] = vec2<u32>(base_offset, count);
}
