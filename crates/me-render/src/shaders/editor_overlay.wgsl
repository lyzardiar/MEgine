// Unity-grade Editor Viewport Overlays:
// 1. Analytical Anti-Aliased Infinite Dual-Scale World Grid (`fwidth`, 1m/10m/100m adaptive LOD,
//    crisp X-red / Z-blue world axes, smooth horizon & grazing-angle fade, hardware depth tested)
// 2. Solid 3D Shaded Transform Gizmos (cones, cylinders, cubes, torus rings, planar drag squares)
// 3. Helper Lines (Selection AABB, Light spheres, Camera frustum)

struct OverlayUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>, // xyz = camera world pos, w = output_is_srgb
    resolved_msaa_depth: u32,
};

@group(0) @binding(0) var<uniform> u: OverlayUniforms;

fn srgb_to_linear_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    return select(pow((x + 0.055) / 1.055, 2.4), x / 12.92, x <= 0.04045);
}

fn encode_color(c: vec4<f32>) -> vec4<f32> {
    if (u.camera_pos.w > 0.5) {
        return vec4<f32>(
            srgb_to_linear_ch(c.r),
            srgb_to_linear_ch(c.g),
            srgb_to_linear_ch(c.b),
            c.a,
        );
    }
    return c;
}

// ---------- 1. Analytical Anti-Aliased Infinite Ground Grid ----------

struct GridVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

struct GridDepthOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@vertex
fn vs_grid(@builtin(vertex_index) vid: u32) -> GridVsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>( 1.0, -1.0), vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>( 1.0,  1.0), vec2<f32>(-1.0,  1.0),
    );
    let c = corners[vid];
    var out: GridVsOut;
    out.clip_pos = vec4<f32>(c, 0.0, 1.0);
    out.ndc = c;
    return out;
}

fn grid_line_alpha(coord: vec2<f32>, spacing: f32, thickness_px: f32) -> f32 {
    let p = coord / spacing;
    let deriv = max(fwidth(p), vec2<f32>(1e-5));
    let grid = abs(fract(p - 0.5) - 0.5) / deriv;
    let line = min(grid.x, grid.y);
    return 1.0 - smoothstep(thickness_px - 0.55, thickness_px + 0.65, line);
}

fn eval_infinite_grid(ndc: vec2<f32>) -> vec4<f32> {
    let near_h = u.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0);
    let far_h  = u.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let near_p = near_h.xyz / max(abs(near_h.w), 1e-6) * sign(near_h.w);
    let far_p  = far_h.xyz / max(abs(far_h.w), 1e-6) * sign(far_h.w);
    let ray_dir = far_p - near_p;
    let safe_dy = select(ray_dir.y, 1e-4, abs(ray_dir.y) < 1e-4);
    let t = -near_p.y / safe_dy;
    let valid = (abs(ray_dir.y) >= 1e-5) && (t > 0.0) && (t < 1.0);
    let wp = near_p + ray_dir * clamp(t, 0.0, 1.0);

    let cam = u.camera_pos.xyz;
    let cam_h = max(abs(cam.y), 1.0);

    // Smooth Unity logarithmic LOD scale (1m -> 10m -> 100m as camera rises)
    let log_h = log2(cam_h * 0.45) / log2(10.0);
    let lod = floor(max(log_h, 0.0));
    let lod_frac = fract(max(log_h, 0.0));
    let s0 = pow(10.0, lod);
    let s1 = s0 * 10.0;
    let s2 = s1 * 10.0;

    // Evaluate all fwidth() derivatives in uniform control flow before discarding
    let g0 = grid_line_alpha(wp.xz, s0, 0.90) * (1.0 - lod_frac);
    let g1 = grid_line_alpha(wp.xz, s1, 1.15);
    let g2 = grid_line_alpha(wp.xz, s2, 1.35) * lod_frac;

    let fw = max(fwidth(wp.xz), vec2<f32>(1e-5));
    let x_axis = 1.0 - smoothstep(0.65, 1.90, abs(wp.z) / fw.y);
    let z_axis = 1.0 - smoothstep(0.65, 1.90, abs(wp.x) / fw.x);

    if (!valid) {
        return vec4<f32>(0.0);
    }

    // Distance & grazing angle fade so horizon is silky smooth with zero Moire shimmer
    let dist_xz = length(wp.xz - cam.xz);
    let max_dist = clamp(cam_h * 28.0, 110.0, 1600.0);
    let dist_fade = 1.0 - smoothstep(max_dist * 0.16, max_dist, dist_xz);
    let view_dir = normalize(cam - wp);
    let angle_fade = smoothstep(0.012, 0.13, abs(view_dir.y));
    let fade = dist_fade * angle_fade;

    var col = vec3<f32>(0.68, 0.72, 0.78);
    var alpha = max(max(g0 * 0.24, g1 * 0.42), g2 * 0.48);
    if (g1 > 0.1 || g2 > 0.1) {
        col = mix(col, vec3<f32>(0.82, 0.86, 0.92), clamp(max(g1, g2), 0.0, 1.0));
    }
    if (x_axis > 0.02) {
        col = mix(col, vec3<f32>(0.96, 0.30, 0.28), x_axis);
        alpha = max(alpha, x_axis * 0.85);
    }
    if (z_axis > 0.02) {
        col = mix(col, vec3<f32>(0.26, 0.58, 0.99), z_axis);
        alpha = max(alpha, z_axis * 0.85);
    }
    alpha *= fade;
    return vec4<f32>(col, alpha);
}

@fragment
fn fs_grid(in: GridVsOut) -> GridDepthOut {
    let pixel_ndc = fwidth(in.ndc);
    let grid_col = eval_infinite_grid(in.ndc);
    // The inverse projection's Y row is the equation of world Y=0 in NDC.
    let plane = vec4<f32>(u.inv_view_proj[0].y, u.inv_view_proj[1].y, u.inv_view_proj[2].y, u.inv_view_proj[3].y);
    if (grid_col.a < 0.004 || plane.z == 0.0) {
        discard;
    }
    let center_depth = -dot(plane.xyw, vec3<f32>(in.ndc, 1.0)) / plane.z;
    let pixel_depth = abs(plane.xy / plane.z) * pixel_ndc;
    // Resolved 4x depth uses the nearest subsample, within 3/8 pixel on each axis.
    let sample_depth_margin = select(0.0, 0.375 * (pixel_depth.x + pixel_depth.y), u.resolved_msaa_depth != 0u);
    // Allow four Depth32Float rounding steps near depth 1 in either path.
    let depth_margin = sample_depth_margin + 4.0 / 16777216.0;
    var out: GridDepthOut;
    out.color = encode_color(grid_col);
    out.depth = clamp(center_depth - depth_margin, 0.0, 1.0);
    return out;
}

@fragment
fn fs_grid_nodepth(in: GridVsOut) -> @location(0) vec4<f32> {
    let grid_col = eval_infinite_grid(in.ndc);
    if (grid_col.a < 0.004) {
        discard;
    }
    return encode_color(grid_col);
}

// ---------- 2. Solid 3D Shaded Unity Gizmos ----------

struct SolidVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_solid(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
) -> SolidVsOut {
    var out: SolidVsOut;
    out.clip_pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.world_normal = normal;
    out.color = color;
    return out;
}

@fragment
fn fs_solid(in: SolidVsOut) -> @location(0) vec4<f32> {
    let n_len = length(in.world_normal);
    if (n_len < 0.1) {
        // Unlit translucent planar drag square or flat accent
        return encode_color(in.color);
    }
    let n = in.world_normal / n_len;
    let v = normalize(u.camera_pos.xyz - in.world_pos);
    let key_dir = normalize(v + vec3<f32>(0.35, 0.65, 0.25));
    let ndl = dot(n, key_dir) * 0.5 + 0.5;
    let spec = pow(max(dot(n, normalize(v + key_dir)), 0.0), 20.0) * 0.28;
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.14;
    let shaded = in.color.rgb * (0.58 + 0.52 * ndl) + vec3<f32>(spec + rim);
    return encode_color(vec4<f32>(clamp(shaded, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a));
}

// ---------- 3. Helper Lines (Selection AABB, Lights, Camera Frustum) ----------

struct LineVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> LineVsOut {
    var out: LineVsOut;
    out.clip_pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.color = color;
    return out;
}

@vertex
fn vs_line_depth_biased(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> LineVsOut {
    var out: LineVsOut;
    let cp = u.view_proj * vec4<f32>(pos, 1.0);
    out.clip_pos = vec4<f32>(cp.x, cp.y, max(cp.z - 0.0002 * cp.w, 0.0), cp.w);
    out.color = color;
    return out;
}

@fragment
fn fs_line(in: LineVsOut) -> @location(0) vec4<f32> {
    return encode_color(in.color);
}
