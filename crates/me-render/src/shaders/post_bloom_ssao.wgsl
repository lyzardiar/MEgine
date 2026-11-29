// Real 5-Mip Dual-Kawase / Jimenez Anti-Flicker HDR Bloom + Half-Res Depth SSAO + Bilateral Blur.

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>,
    env_post: vec4<f32>, // x=exposure_ev, y=bloom_intensity, z=bloom_threshold, w=ssao_radius
    amb_ibl: vec4<f32>,
    params: vec4<u32>,
    local_shadow_vp0: mat4x4<f32>,
    local_shadow_vp1: mat4x4<f32>,
    local_shadow_vp2: mat4x4<f32>,
    local_shadow_vp3: mat4x4<f32>,
    local_shadow_indices: vec4<i32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(3.0, 1.0), vec2<f32>(-1.0, 1.0));
    var uv = array<vec2<f32>, 3>(vec2<f32>(0.0, 2.0), vec2<f32>(2.0, 0.0), vec2<f32>(0.0, 0.0));
    var out: VsOut;
    out.clip_pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

// --- Bind Group for Bloom Passes (src_tex + sampler + globals) ---
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> globals: FrameGlobals;

fn soft_threshold(c: vec3<f32>, threshold: f32) -> vec3<f32> {
    // Clamp extreme fireflies (e.g., 350-intensity bulbs) cleanly while preserving vivid hue
    let safe_c = min(c, vec3<f32>(12.0));
    let luma = max(safe_c.r, max(safe_c.g, safe_c.b));
    let knee = threshold * 0.35;
    let soft = clamp(luma - threshold + knee, 0.0, 2.0 * knee);
    let contrib = max(luma - threshold, (soft * soft) / max(4.0 * knee, 1e-4));
    return safe_c * (contrib / max(luma, 1e-4));
}

fn karis_weight(c: vec3<f32>) -> f32 {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return 1.0 / (1.0 + l);
}

// Jimenez 13-tap Karis-weighted prefilter + first downsample (eliminates firefly flickering & star petals)
@fragment
fn fs_bloom_prefilter(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    let th = globals.env_post.z;

    let a = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0, -2.0) * t).rgb, th);
    let b = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0, -2.0) * t).rgb, th);
    let c = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0, -2.0) * t).rgb, th);
    let d = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-1.0, -1.0) * t).rgb, th);
    let e = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 1.0, -1.0) * t).rgb, th);
    let f = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0,  0.0) * t).rgb, th);
    let g = soft_threshold(textureSample(src_tex, src_sampler, in.uv).rgb, th);
    let h = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0,  0.0) * t).rgb, th);
    let i = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-1.0,  1.0) * t).rgb, th);
    let j = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 1.0,  1.0) * t).rgb, th);
    let k = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0,  2.0) * t).rgb, th);
    let l = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0,  2.0) * t).rgb, th);
    let m = soft_threshold(textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0,  2.0) * t).rgb, th);

    let g0 = (d + e + i + j) * 0.25;
    let g1 = (a + b + f + g) * 0.25;
    let g2 = (b + c + g + h) * 0.25;
    let g3 = (f + g + k + l) * 0.25;
    let g4 = (g + h + l + m) * 0.25;

    let w0 = karis_weight(g0) * 0.5;
    let w1 = karis_weight(g1) * 0.125;
    let w2 = karis_weight(g2) * 0.125;
    let w3 = karis_weight(g3) * 0.125;
    let w4 = karis_weight(g4) * 0.125;
    let col = (g0 * w0 + g1 * w1 + g2 * w2 + g3 * w3 + g4 * w4) / max(w0 + w1 + w2 + w3 + w4, 1e-4);
    return vec4<f32>(col, 1.0);
}

// Smooth 13-tap Dual-Kawase / Jimenez pyramid downsample
@fragment
fn fs_bloom_down(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    let a = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0, -2.0) * t).rgb;
    let b = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0, -2.0) * t).rgb;
    let c = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0, -2.0) * t).rgb;
    let d = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-1.0, -1.0) * t).rgb;
    let e = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 1.0, -1.0) * t).rgb;
    let f = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0,  0.0) * t).rgb;
    let g = textureSample(src_tex, src_sampler, in.uv).rgb;
    let h = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0,  0.0) * t).rgb;
    let i = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-1.0,  1.0) * t).rgb;
    let j = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 1.0,  1.0) * t).rgb;
    let k = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0,  2.0) * t).rgb;
    let l = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0,  2.0) * t).rgb;
    let m = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0,  2.0) * t).rgb;
    var col = g * 0.125;
    col += (a + c + k + m) * 0.03125;
    col += (b + f + h + l) * 0.0625;
    col += (d + e + i + j) * 0.125;
    return vec4<f32>(col, 1.0);
}

// Smooth 9-tap tent upsample with per-level scatter decay (0.68) so bulbs get rich vibrant halos
// matching reference without washing the entire frame in wide milky fog.
@fragment
fn fs_bloom_up(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.00 / max(dims, vec2<f32>(1.0));
    var col = textureSample(src_tex, src_sampler, in.uv).rgb * 4.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x,  0.0)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x,  0.0)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0, -t.y)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0,  t.y)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb;
    return vec4<f32>(col * (0.68 / 16.0), 1.0);
}

// --- Bind Group for Depth SSAO Pass ---
@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(1) var depth_sampler: sampler;

fn reconstruct_world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let clip = vec4<f32>(ndc, depth, 1.0);
    let wp = globals.inv_view_proj * clip;
    return wp.xyz / max(abs(wp.w), 1e-5) * sign(wp.w);
}

@fragment
fn fs_ssao(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(depth_tex));
    let px = vec2<i32>(clamp(in.uv * dims, vec2<f32>(0.0), dims - vec2<f32>(1.0)));
    let center_d = textureLoad(depth_tex, px, 0);
    if (center_d >= 0.99995) {
        return vec4<f32>(1.0, 1.0, 1.0, 0.0);
    }
    let radius = globals.env_post.w;
    if (radius <= 0.001) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }
    let center_pos = reconstruct_world_pos(in.uv, center_d);
    let view_dist = length(center_pos - globals.camera_pos.xyz);
    let inv_dims = 1.0 / max(dims, vec2<f32>(1.0));

    // Estimate surface normal from neighboring depth samples
    let px_r = min(px + vec2<i32>(1, 0), vec2<i32>(dims) - vec2<i32>(1));
    let px_d = min(px + vec2<i32>(0, 1), vec2<i32>(dims) - vec2<i32>(1));
    let pos_r = reconstruct_world_pos((vec2<f32>(px_r) + 0.5) * inv_dims, textureLoad(depth_tex, px_r, 0));
    let pos_d = reconstruct_world_pos((vec2<f32>(px_d) + 0.5) * inv_dims, textureLoad(depth_tex, px_d, 0));
    let n = normalize(cross(pos_d - center_pos, pos_r - center_pos));

    // Screen-space radius scaled gently with distance (tight contact grounding, zero wide smudges)
    let screen_r = clamp((radius * 0.34) / max(view_dist, 0.45), 0.003, 0.028);
    let angle = fract(sin(dot(floor(in.uv * dims), vec2<f32>(12.9898, 78.233))) * 43758.5453) * 6.2831853;
    let ca = cos(angle);
    let sa = sin(angle);
    let rot = mat2x2<f32>(vec2<f32>(ca, sa), vec2<f32>(-sa, ca));

    let taps = array<vec2<f32>, 12>(
        vec2<f32>( 0.25,  0.10), vec2<f32>(-0.22,  0.18), vec2<f32>( 0.12, -0.28), vec2<f32>(-0.18, -0.22),
        vec2<f32>( 0.52,  0.22), vec2<f32>(-0.48,  0.34), vec2<f32>( 0.30, -0.52), vec2<f32>(-0.36, -0.46),
        vec2<f32>( 0.85,  0.15), vec2<f32>(-0.78,  0.42), vec2<f32>( 0.40, -0.82), vec2<f32>(-0.55, -0.75),
    );
    var occ = 0.0;
    for (var i = 0; i < 12; i++) {
        let off = rot * taps[i] * screen_r;
        let suv = clamp(in.uv + off, vec2<f32>(0.002), vec2<f32>(0.998));
        let spx = vec2<i32>(clamp(suv * dims, vec2<f32>(0.0), dims - vec2<f32>(1.0)));
        let sd = textureLoad(depth_tex, spx, 0);
        if (sd >= 0.99995) { continue; }
        let spos = reconstruct_world_pos(suv, sd);
        let diff = spos - center_pos;
        let dist = length(diff);
        if (dist > 0.015 && dist < radius * 1.15) {
            let dir = diff / dist;
            let nd = dot(n, dir);
            let range_fade = clamp(1.0 - dist / (radius * 1.15), 0.0, 1.0);
            occ += max(nd - 0.16, 0.0) * range_fade * range_fade;
        }
    }
    let ao = clamp(1.0 - (occ / 12.0) * 1.35, 0.48, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}

// Bilateral 5x5 blur on SSAO texture to remove noise while keeping architectural edges crisp
@fragment
fn fs_ssao_blur(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    let center_s = textureSample(src_tex, src_sampler, in.uv);
    let center = center_s.r;
    var sum = center * 0.25;
    var wsum = 0.25;
    let offs = array<vec2<f32>, 8>(
        vec2<f32>(-1.5, -1.5), vec2<f32>( 0.0, -1.5), vec2<f32>( 1.5, -1.5),
        vec2<f32>(-1.5,  0.0),                        vec2<f32>( 1.5,  0.0),
        vec2<f32>(-1.5,  1.5), vec2<f32>( 0.0,  1.5), vec2<f32>( 1.5,  1.5),
    );
    for (var i = 0; i < 8; i++) {
        let s = textureSample(src_tex, src_sampler, clamp(in.uv + offs[i] * t, vec2<f32>(0.001), vec2<f32>(0.999))).r;
        let w = exp(-abs(s - center) * 6.0) * 0.125;
        sum += s * w;
        wsum += w;
    }
    let ao = sum / max(wsum, 1e-4);
    return vec4<f32>(ao, ao, ao, center_s.a);
}
