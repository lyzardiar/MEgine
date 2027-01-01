// Advanced PBR BRDF lobes (Kulla & Conty 2017 Anisotropic GGX, Clearcoat, Subsurface Scattering).
// Appended to pbr_forward.wgsl by compose_forward.

struct AnisoFrame {
    t: vec3<f32>,
    b: vec3<f32>,
    ax: f32,
    ay: f32,
};

fn build_aniso_frame(n: vec3<f32>, raw_tangent: vec4<f32>, roughness: f32, anisotropy: f32, rotation: f32) -> AnisoFrame {
    let t_proj = raw_tangent.xyz - n * dot(raw_tangent.xyz, n);
    var t_base: vec3<f32>;
    if (dot(t_proj, t_proj) > 1e-6) {
        t_base = normalize(t_proj);
    } else {
        let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.99);
        t_base = normalize(cross(up, n));
    }
    let sign_b = select(1.0, raw_tangent.w, abs(raw_tangent.w) > 0.5);
    let b_base = cross(n, t_base) * sign_b;
    let c = cos(rotation);
    let s = sin(rotation);
    let t = t_base * c + b_base * s;
    let b = -t_base * s + b_base * c;
    let alpha = roughness * roughness;
    let aspect = sqrt(max(1.0 - 0.9 * abs(anisotropy), 0.02));
    var ax = max(alpha / aspect, 0.002);
    var ay = max(alpha * aspect, 0.002);
    if (anisotropy < 0.0) {
        let tmp = ax;
        ax = ay;
        ay = tmp;
    }
    return AnisoFrame(t, b, ax, ay);
}

// Kulla & Conty 2017 / Burley anisotropic GGX NDF (scaled to avoid low-roughness underflow).
fn distribution_ggx_aniso(n_dot_h: f32, t_dot_h: f32, b_dot_h: f32, ax: f32, ay: f32) -> f32 {
    let tx = t_dot_h / max(ax, 1e-4);
    let by = b_dot_h / max(ay, 1e-4);
    let nh = max(n_dot_h, 0.0);
    let d = tx * tx + by * by + nh * nh;
    return INV_PI / max(ax * ay * d * d, 1e-12);
}

// Heitz correlated Smith GGX visibility term for anisotropic surfaces.
fn visibility_smith_aniso(t_dot_v: f32, b_dot_v: f32, t_dot_l: f32, b_dot_l: f32, n_dot_v: f32, n_dot_l: f32, ax: f32, ay: f32) -> f32 {
    let gv = n_dot_l * length(vec3<f32>(ax * t_dot_v, ay * b_dot_v, n_dot_v));
    let gl = n_dot_v * length(vec3<f32>(ax * t_dot_l, ay * b_dot_l, n_dot_l));
    return 0.5 / max(gv + gl, 1e-5);
}

fn eval_pbr_aniso(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    min_alpha: f32,
    energy_comp: vec3<f32>,
    frame: AnisoFrame,
) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) { return vec3<f32>(0.0); }
    let n_dot_v = max(dot(n, v), 1e-4);
    let half_dir = v + l;
    let half_len_sq = dot(half_dir, half_dir);
    if (half_len_sq < 1e-8) { return albedo * ((1.0 - metallic) * 0.96 * INV_PI * n_dot_l); }
    let h = half_dir * inverseSqrt(half_len_sq);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);
    let ax = max(frame.ax, min_alpha);
    let ay = max(frame.ay, min_alpha);
    let d = distribution_ggx_aniso(n_dot_h, dot(frame.t, h), dot(frame.b, h), ax, ay);
    let vis = visibility_smith_aniso(dot(frame.t, v), dot(frame.b, v), dot(frame.t, l), dot(frame.b, l), n_dot_v, n_dot_l, ax, ay);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let f = fresnel_schlick(h_dot_v, f0);
    let spec = (d * vis * f) * energy_comp;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo * INV_PI + spec) * n_dot_l;
}

fn eval_aniso_reflection_dir(n: vec3<f32>, v: vec3<f32>, frame: AnisoFrame, roughness: f32, anisotropy: f32) -> vec3<f32> {
    let bend_dir = select(frame.t, frame.b, anisotropy < 0.0);
    let raw_bent = cross(cross(bend_dir, v), bend_dir);
    let raw_len_sq = dot(raw_bent, raw_bent);
    let bent = select(n, raw_bent * inverseSqrt(max(raw_len_sq, 1e-8)), raw_len_sq > 1e-8);
    let mixed = mix(n, bent, clamp(abs(anisotropy) * (1.0 - roughness * 0.5), 0.0, 0.85));
    let mixed_len_sq = dot(mixed, mixed);
    let aniso_normal = select(n, mixed * inverseSqrt(max(mixed_len_sq, 1e-8)), mixed_len_sq > 1e-8);
    return reflect(-v, aniso_normal);
}

fn eval_clearcoat_lobe(cc_n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, cc_rough: f32, min_alpha: f32) -> vec2<f32> {
    let ndl = max(dot(cc_n, l), 0.0);
    if (ndl <= 0.0) { return vec2<f32>(0.0); }
    let ndv = max(dot(cc_n, v), 1e-4);
    let half_dir = v + l;
    let half_len_sq = dot(half_dir, half_dir);
    if (half_len_sq < 1e-8) { return vec2<f32>(0.0); }
    let h = half_dir * inverseSqrt(half_len_sq);
    let ndh = dot(cc_n, h);
    let hdv = max(dot(h, v), 0.0);
    let f = fresnel_schlick(hdv, vec3<f32>(0.04)).x;
    let d = distribution_ggx(ndh, cc_rough, min_alpha);
    let g = geometry_smith(ndv, ndl, cc_rough);
    let spec = (d * g * f) / max(4.0 * ndv * ndl, 1e-4);
    return vec2<f32>(spec * ndl, f);
}

fn eval_subsurface_lobe(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    sss_color: vec3<f32>,
    wrap: f32,
    thickness: f32,
) -> vec3<f32> {
    let raw_ndl = dot(n, l);
    let denom = (1.0 + wrap) * (1.0 + wrap);
    let wrapped = clamp((raw_ndl + wrap) / max(denom, 1e-4), 0.0, 1.0);
    let extra_wrap = max(wrapped - max(raw_ndl, 0.0), 0.0);
    let back_l = normalize(l + n * (0.25 + 0.35 * wrap));
    let trans_atten = exp(-thickness * 0.5);
    let backlit = pow(clamp(dot(v, -back_l), 0.0, 1.0), 3.0) * trans_atten;
    return sss_color * (extra_wrap * 0.65 + backlit * 0.85) * INV_PI;
}

fn cluster_tile_index(clip_xy: vec2<f32>, world_pos: vec3<f32>) -> u32 {
    let gx = globals.cluster_params_1.x;
    let gy = globals.cluster_params_1.y;
    let gz = globals.cluster_params_1.z;
    let tx = min(u32(max(clip_xy.x, 0.0) * globals.cluster_params_0.x * f32(gx)), gx - 1u);
    let ty = min(u32(max(clip_xy.y, 0.0) * globals.cluster_params_0.y * f32(gy)), gy - 1u);
    let view_z = max(dot(world_pos - globals.camera_pos.xyz, globals.cam_forward.xyz), 1e-4);
    let slice_f = floor(log(view_z) * globals.cluster_params_0.z + globals.cluster_params_0.w);
    let tz = u32(clamp(slice_f, 0.0, f32(gz - 1u)));
    return (tz * gy + ty) * gx + tx;
}
