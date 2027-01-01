// Forward fragment entry points that also write the decal receiver attachment.
// R = layer index (1..=32, 0 = no receiver), GB = octahedral shading normal,
// A = packed 6-bit roughness + 5-bit metallic as exact f16 integer 0..=2047.

struct ReceiverOut {
    @location(0) color: vec4<f32>,
    @location(1) layer: vec4<f32>,
};

struct ReceiverCutoutOut {
    @location(0) color: vec4<f32>,
    @location(1) layer: vec4<f32>,
    @builtin(sample_mask) mask: u32,
};

fn decal_oct_encode(v_in: vec3<f32>) -> vec2<f32> {
    let len2 = dot(v_in, v_in);
    let v = select(vec3<f32>(0.0, 1.0, 0.0), v_in * inverseSqrt(max(len2, 1e-12)), len2 > 1e-12);
    let inv_l1 = 1.0 / max(abs(v.x) + abs(v.y) + abs(v.z), 1e-6);
    var p = v.xy * inv_l1;
    if v.z < 0.0 {
        let sx = select(-1.0, 1.0, p.x >= 0.0);
        let sy = select(-1.0, 1.0, p.y >= 0.0);
        p = vec2<f32>((1.0 - abs(p.y)) * sx, (1.0 - abs(p.x)) * sy);
    }
    return p;
}

fn receiver_data(in: VsOut, front_facing: bool, surface: ForwardSurface) -> vec4<f32> {
    let obj = objects[in.obj_idx];
    let layer = f32(countTrailingZeros(obj.skin_info.w) + 1u);
    let normal_layer = i32(obj.emissive.w + 0.5);
    let orm_layer = i32(obj.tex_extra.x + 0.5);
    let graph = surface.channels;

    var orm = vec3<f32>(1.0);
    if (orm_layer > 0 && (graph.roughness < 0.0 || graph.metallic < 0.0)) {
        orm = textureSampleGrad(orm_array, mat_sampler, in.uv, orm_layer, surface.duv_dx, surface.duv_dy).rgb;
    }
    let roughness = clamp(select(obj.mr_model.y * orm.g, graph.roughness, graph.roughness >= 0.0), 0.045, 1.0);
    let metallic = clamp(select(obj.mr_model.x * orm.b, graph.metallic, graph.metallic >= 0.0), 0.0, 1.0);

    let model_id = u32(obj.mr_model.z + 0.5);
    let shadow_normal = select(-surface.world_normal, surface.world_normal, front_facing);
    let ng = select(shadow_normal, surface.world_normal, model_id == 4u);
    var n = ng;
    if (normal_layer > 0 || graph.normal.x >= 0.0) {
        let t_raw = in.world_tangent.xyz - ng * dot(in.world_tangent.xyz, ng);
        let t_len = length(t_raw);
        if (t_len > 1e-4) {
            var encoded_normal = graph.normal;
            if (encoded_normal.x < 0.0) {
                encoded_normal = textureSampleGrad(normal_array, mat_sampler, in.uv, normal_layer, surface.duv_dx, surface.duv_dy).xyz;
            }
            let raw_normal = encoded_normal * 2.0 - vec3<f32>(1.0);
            let n_scale = obj.flags.y;
            let tex_normal = vec3<f32>(raw_normal.x * n_scale, raw_normal.y * n_scale, raw_normal.z);
            let t = t_raw / t_len;
            let b = cross(ng, t) * select(1.0, in.world_tangent.w, abs(in.world_tangent.w) > 0.5);
            n = normalize(t * tex_normal.x + b * tex_normal.y + ng * max(tex_normal.z, 0.05));
        }
    }

    let oct = decal_oct_encode(n);
    let rm = round(clamp(roughness, 0.0, 1.0) * 63.0) * 32.0 + round(clamp(metallic, 0.0, 1.0) * 31.0);
    // Zero R means no receiver. Rgba16Float stores layer index and packed R/M integers exactly.
    return vec4<f32>(layer, oct.x, oct.y, rm);
}

fn cutout_msaa_surface(in: VsOut, front_facing: bool, surface: ForwardSurface) -> CutoutMsaaOut {
    let res = fs_main_surface(in, front_facing, surface);
    let cov = clamp(res.a, 0.0, 1.0);
    let count = u32(clamp(floor(cov * 4.0 + 0.5), 0.0, 4.0));
    if (count == 0u) {
        discard;
    }
    var base_mask = 0xFu;
    if (count == 1u) {
        base_mask = 0x1u;
    } else if (count == 2u) {
        base_mask = 0x5u;
    } else if (count == 3u) {
        base_mask = 0x7u;
    }
    let px = vec2<u32>(in.clip_pos.xy);
    let rot = ((px.x & 1u) + ((px.y & 1u) << 1u)) & 3u;
    let mask = ((base_mask << rot) | (base_mask >> (4u - rot))) & 0xFu;
    return CutoutMsaaOut(vec4<f32>(res.rgb, 1.0), mask);
}

@fragment
fn fs_main_receiver(in: VsOut, @builtin(front_facing) front_facing: bool) -> ReceiverOut {
    let surface = prepare_surface(in, front_facing);
    let receiver = receiver_data(in, front_facing, surface);
    return ReceiverOut(fs_main_surface(in, front_facing, surface), receiver);
}

@fragment
fn fs_opaque_msaa_receiver(in: VsOut, @builtin(front_facing) front_facing: bool) -> ReceiverOut {
    let surface = prepare_surface(in, front_facing);
    let receiver = receiver_data(in, front_facing, surface);
    return ReceiverOut(shade_surface(in, front_facing, surface, 1.0, true), receiver);
}

@fragment
fn fs_main_a2c_receiver(in: VsOut, @builtin(front_facing) front_facing: bool) -> ReceiverCutoutOut {
    let surface = prepare_surface(in, front_facing);
    let receiver = receiver_data(in, front_facing, surface);
    let cutout = cutout_msaa_surface(in, front_facing, surface);
    return ReceiverCutoutOut(cutout.color, receiver, cutout.mask);
}
