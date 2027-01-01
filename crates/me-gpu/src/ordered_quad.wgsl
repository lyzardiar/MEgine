struct Uniforms {
    view_proj: mat4x4<f32>,
    light_stride: vec4<u32>,
    slice_global: array<vec4<f32>, 5>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var soft_clips: texture_2d<f32>;
@group(1) @binding(0) var sprite_tex: texture_2d<f32>;
@group(1) @binding(2) var linear_clamp: sampler;
@group(1) @binding(3) var nearest_clamp: sampler;
@group(2) @binding(0) var glyph_atlas: texture_2d<f32>;
@group(2) @binding(1) var lightmap_tex: texture_2d_array<f32>;
@group(2) @binding(2) var canvas_coverage: texture_2d<f32>;
@group(2) @binding(3) var canvas_outline: texture_2d<f32>;
@group(3) @binding(0) var normal_tex: texture_2d<f32>;

override encode_srgb: bool = false;

struct QuadGeometry {
    @location(0) origin: vec3<f32>,
    @location(1) axis_x: vec3<f32>,
    @location(2) axis_y: vec3<f32>,
};

struct ProjectedGeometry {
    @location(0) position_0: vec4<f32>,
    @location(1) position_1: vec4<f32>,
    @location(2) position_2: vec4<f32>,
    @location(9) corner_0: vec2<f32>,
    @location(10) corner_1: vec2<f32>,
    @location(11) corner_2: vec2<f32>,
};

struct QuadMaterial {
    @location(3) color: vec4<f32>,
    @location(4) uv_rect: vec4<f32>,
    @location(5) clip_edges: vec4<f32>,
    @location(6) rect_size_radius: vec3<f32>,
    @location(7) kind_texture_filter: vec3<u32>,
    @location(8) uv_clamp: vec4<f32>,
    @location(12) normal_uv_rect: vec4<f32>,
    @location(13) normal_uv_clamp: vec4<f32>,
    @location(14) normal_params: vec4<u32>,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(perspective) corner: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) clip_edges: vec4<f32>,
    @location(4) @interpolate(flat) rect_size_radius: vec3<f32>,
    @location(5) @interpolate(flat) kind: u32,
    @location(6) @interpolate(flat) texture_slot: u32,
    @location(7) @interpolate(flat) filter_light: u32,
    @location(8) @interpolate(flat) uv_clamp: vec4<f32>,
    @location(9) normal_uv: vec2<f32>,
    @location(10) @interpolate(flat) normal_uv_clamp: vec4<f32>,
    @location(11) @interpolate(flat) normal_params: vec4<u32>,
    @location(12) @interpolate(flat) tangent_basis: vec4<f32>,
    @location(13) @interpolate(flat) soft_clip_range: vec3<u32>,
};

const CANVAS_GRADIENT: u32 = 0x400u;
const WORLD_TRIANGLE: u32 = 0x800u;
const ALPHA_PREVIEW: u32 = 0x1000u;
const MASK_COLOR: u32 = 0x2000u;

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    let c = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn quad_output(position: vec4<f32>, corner: vec2<f32>, quad: QuadMaterial, tangent_basis: vec4<f32>) -> VsOut {
    var out: VsOut;
    out.position = position;
    out.uv = mix(quad.uv_rect.xy, quad.uv_rect.zw, corner);
    out.corner = corner;
    out.color = vec4<f32>(srgb_to_linear(quad.color.rgb), clamp(quad.color.a, 0.0, 1.0));
    out.clip_edges = quad.clip_edges;
    out.rect_size_radius = quad.rect_size_radius;
    out.kind = quad.kind_texture_filter.x;
    out.texture_slot = quad.kind_texture_filter.y;
    out.filter_light = quad.kind_texture_filter.z;
    out.uv_clamp = quad.uv_clamp;
    out.normal_uv = mix(quad.normal_uv_rect.xy, quad.normal_uv_rect.zw, corner);
    out.normal_uv_clamp = quad.normal_uv_clamp;
    out.normal_params = quad.normal_params;
    out.tangent_basis = tangent_basis;
    if (out.kind == 6u) {
        // Trail material uses the flat color slots for linear endpoints and corner.x for interpolation.
        out.color = quad.color;
        out.normal_uv_clamp = quad.normal_uv_rect;
    } else if (out.kind == 7u) {
        // LineRenderer2D already stores straight-alpha linear RGBA.
        out.color = quad.color;
    } else if (out.kind == 8u) {
        // Carry linear outline_color and shadow_color as flat varyings for SDF glyphs.
        out.normal_uv_clamp = quad.normal_uv_rect;
        out.tangent_basis = quad.normal_uv_clamp;
    } else if ((out.filter_light & CANVAS_GRADIENT) != 0u) {
        // Carry the unclamped coordinate through perspective interpolation, including clipped vertices.
        let axis = select(corner.x, corner.y, (quad.normal_params.z & 1u) != 0u);
        out.normal_uv = vec2<f32>(bitcast<f32>(quad.normal_params.x) + axis * bitcast<f32>(quad.normal_params.y), 0.0);
        out.normal_uv_clamp = quad.normal_uv_rect;
        out.tangent_basis = quad.normal_uv_clamp;
    }
    return out;
}

fn tangent_unit(edge: vec2<f32>, fallback: vec2<f32>) -> vec2<f32> {
    let len_sq = dot(edge, edge);
    if (len_sq > 1e-12) { return edge * inverseSqrt(len_sq); }
    return fallback;
}

struct ParticleVertex {
    @location(0) origin: vec4<f32>,
    @location(1) axes: vec4<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) uv: vec4<f32>,
    @location(8) uv_clamp: vec4<f32>,
    @location(7) material: vec4<u32>,
};

@vertex
fn vs_particle(@builtin(vertex_index) vid: u32, particle: ParticleVertex) -> VsOut {
    let points = array(0u, 1u, 2u, 2u, 1u, 3u);
    let i = points[vid];
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let xy = particle.origin.xy + particle.axes.xy * corner.x + particle.axes.zw * corner.y;
    let world = vec4<f32>(xy, particle.origin.z, 1.0);
    let material = particle.material;
    let unclip = vec4<f32>(-3.402823466e38, -3.402823466e38, 3.402823466e38, 3.402823466e38);
    let texel = vec3<f32>(bitcast<f32>(material.z), bitcast<f32>(material.w), 0.0);
    let quad = QuadMaterial(particle.tint, particle.uv, unclip, texel, vec3<u32>(material.x & 0xffu, material.x >> 8u, material.y), particle.uv_clamp, vec4<f32>(0.0), vec4<f32>(0.0), vec4<u32>(0u));
    var out = quad_output(u.view_proj * world, corner, quad, vec4<f32>(1.0, 0.0, 0.0, 1.0));
    out.color = vec4<f32>(particle.tint.rgb, clamp(particle.tint.a, 0.0, 1.0));
    return out;
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, geometry: QuadGeometry, quad: QuadMaterial) -> VsOut {
    let corner = vec2<f32>(f32(vid & 1u), f32(vid >> 1u));
    let world = geometry.origin + geometry.axis_x * corner.x + geometry.axis_y * corner.y;
    var tangent_basis = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    if ((quad.kind_texture_filter.z & CANVAS_GRADIENT) == 0u && (quad.normal_params.y & 0x100u) != 0u) {
        let sx = select(1.0, -1.0, (quad.normal_params.y & 0x200u) != 0u);
        let sy = select(1.0, -1.0, (quad.normal_params.y & 0x400u) != 0u);
        tangent_basis = vec4<f32>(
            tangent_unit(sx * geometry.axis_x.xy, vec2<f32>(1.0, 0.0)),
            tangent_unit(-sy * geometry.axis_y.xy, vec2<f32>(0.0, 1.0)),
        );
    }
    return quad_output(u.view_proj * vec4<f32>(world, 1.0), corner, quad, tangent_basis);
}

@vertex
fn vs_projected(@builtin(vertex_index) vid: u32, geometry: ProjectedGeometry, quad: QuadMaterial) -> VsOut {
    return projected_output(vid, geometry, quad);
}

@vertex
fn vs_projected_soft(@builtin(vertex_index) vid: u32, geometry: ProjectedGeometry, quad: QuadMaterial, @location(15) soft_clip_range: vec3<u32>) -> VsOut {
    var out = projected_output(vid, geometry, quad);
    out.soft_clip_range = soft_clip_range;
    return out;
}

fn projected_output(vid: u32, geometry: ProjectedGeometry, quad: QuadMaterial) -> VsOut {
    let positions = array(geometry.position_0, geometry.position_1, geometry.position_2);
    let corners = array(geometry.corner_0, geometry.corner_1, geometry.corner_2);
    var position = positions[vid];
    if ((quad.kind_texture_filter.z & WORLD_TRIANGLE) != 0u) {
        position = u.view_proj * position;
    }
    var tangent_basis = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    if ((quad.kind_texture_filter.z & CANVAS_GRADIENT) == 0u && (quad.normal_params.y & 0x100u) != 0u) {
        let dp1 = positions[1].xy - positions[0].xy;
        let dp2 = positions[2].xy - positions[0].xy;
        let dc1 = corners[1] - corners[0];
        let dc2 = corners[2] - corners[0];
        let det = dc1.x * dc2.y - dc1.y * dc2.x;
        if (abs(det) > 1e-12) {
            let inv_det = 1.0 / det;
            let tx = (dp1 * dc2.y - dp2 * dc1.y) * inv_det;
            let ty = (dp2 * dc1.x - dp1 * dc2.x) * inv_det;
            let sx = select(1.0, -1.0, (quad.normal_params.y & 0x200u) != 0u);
            let sy = select(1.0, -1.0, (quad.normal_params.y & 0x400u) != 0u);
            tangent_basis = vec4<f32>(
                tangent_unit(sx * tx, vec2<f32>(1.0, 0.0)),
                tangent_unit(-sy * ty, vec2<f32>(0.0, 1.0)),
            );
        }
    }
    return quad_output(position, corners[vid], quad, tangent_basis);
}

const NORMAL_NEUTRAL_U8: f32 = 128.0 / 255.0;
const NORMAL_DEADZONE_U8: f32 = 0.6 / 255.0;

fn decode_tangent_normal(raw_rgb: vec3<f32>, normal_scale: f32) -> vec3<f32> {
    let flat_normal = vec3<f32>(0.0, 0.0, 1.0);
    if (all(raw_rgb < vec3<f32>(0.5 / 255.0))) { return flat_normal; }
    let centered_xy = raw_rgb.xy * 2.0 - 1.0;
    let is_neutral_xy = abs(raw_rgb.xy - vec2<f32>(NORMAL_NEUTRAL_U8)) < vec2<f32>(NORMAL_DEADZONE_U8);
    let n_xy = select(centered_xy, vec2<f32>(0.0), is_neutral_xy) * normal_scale;
    if (all(n_xy == vec2<f32>(0.0))) { return flat_normal; }
    let candidate = vec3<f32>(n_xy, max(raw_rgb.z * 2.0 - 1.0, 1e-4));
    return candidate * inverseSqrt(dot(candidate, candidate));
}

fn sample_normal(in: VsOut, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let uv = clamp(in.normal_uv, in.normal_uv_clamp.xy, in.normal_uv_clamp.zw);
    let mode = in.normal_params.y & 0xffu;
    if (mode == 2u) {
        let packed = in.normal_params.z;
        let origin = vec2<i32>(i32(packed & 0xffffu), i32(packed >> 16u));
        return textureLoad(normal_tex, vec2<i32>(floor(uv)) + origin, 0).rgb;
    }
    if (mode == 1u) { return textureSampleGrad(normal_tex, nearest_clamp, uv, dx, dy).rgb; }
    return textureSampleGrad(normal_tex, linear_clamp, uv, dx, dy).rgb;
}

fn light_energy(in: VsOut, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let px = vec2<u32>(in.position.xy);
    let slice = (in.filter_light >> 16u) & 0xffu;
    let base = slice * u.light_stride.x;
    let layers = textureNumLayers(lightmap_tex);
    // Out-of-range coordinates, including on the white fallback, preserve color.
    if (any(px >= textureDimensions(lightmap_tex)) || base >= layers) { return vec3<f32>(1.0); }
    let coords = vec2<i32>(px);
    let flat_energy = max(textureLoad(lightmap_tex, coords, i32(base), 0).rgb, vec3<f32>(0.0));
    if (u.light_stride.x != 4u || in.kind != 1u || (in.normal_params.y & 0x100u) == 0u || base + 3u >= layers || slice >= 5u) {
        return flat_energy;
    }
    let scale = bitcast<f32>(in.normal_params.w);
    let n_ts = decode_tangent_normal(sample_normal(in, dx, dy), scale);
    let xy = n_ts.x * in.tangent_basis.xy + n_ts.y * in.tangent_basis.zw;
    let n = normalize(vec3<f32>(xy, n_ts.z));
    let point_energy =
        dot(n, LIGHT_BASIS_0) * textureLoad(lightmap_tex, coords, i32(base + 1u), 0).rgb +
        dot(n, LIGHT_BASIS_1) * textureLoad(lightmap_tex, coords, i32(base + 2u), 0).rgb +
        dot(n, LIGHT_BASIS_2) * textureLoad(lightmap_tex, coords, i32(base + 3u), 0).rgb;
    let directional_energy = u.slice_global[slice].rgb + max(point_energy, vec3<f32>(0.0));
    return mix(flat_energy, directional_energy, clamp(scale, 0.0, 1.0));
}

fn sample_sprite(in: VsOut, uv_dx: vec2<f32>, uv_dy: vec2<f32>, base_level: bool) -> vec4<f32> {
    let sprite_uv = clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw);
    let filter_mode = in.filter_light & 0xffu;
    if (filter_mode == 2u) {
        let texel = vec2<i32>(floor(sprite_uv)) + vec2<i32>(in.rect_size_radius.xy);
        return textureLoad(sprite_tex, texel, 0);
    }
    if (filter_mode == 1u) {
        if (base_level) { return textureSampleLevel(sprite_tex, nearest_clamp, sprite_uv, 0.0); }
        return textureSampleGrad(sprite_tex, nearest_clamp, sprite_uv, uv_dx, uv_dy);
    }
    if (base_level) { return textureSampleLevel(sprite_tex, linear_clamp, sprite_uv, 0.0); }
    return textureSampleGrad(sprite_tex, linear_clamp, sprite_uv, uv_dx, uv_dy);
}

fn soft_clip_row(index: u32, width: u32) -> vec4<f32> {
    return textureLoad(soft_clips, vec2<i32>(i32(index % width), i32(index / width)), 0);
}

fn soft_clip_coverage(in: VsOut) -> f32 {
    let width = textureDimensions(soft_clips).x;
    let range = in.soft_clip_range;
    let origin_and_x = soft_clip_row(range.x, width);
    let axis_y = soft_clip_row(range.x + 1u, width).xy;
    let point = origin_and_x.xy + in.corner.x * origin_and_x.zw + in.corner.y * axis_y;
    var coverage = 1.0;
    for (var layer = 0u; layer < range.z; layer++) {
        let row = range.y + layer * 2u;
        let edges = soft_clip_row(row, width);
        let softness = soft_clip_row(row + 1u, width).xy;
        let distance = min(point - edges.xy, edges.zw - point);
        let faded_axes = softness > vec2<f32>(0.0);
        let divisor = select(vec2<f32>(1.0), softness, faded_axes);
        let axis = select(vec2<f32>(1.0), clamp(distance / divisor, vec2<f32>(0.0), vec2<f32>(1.0)), faded_axes);
        coverage *= axis.x * axis.y;
        if (coverage == 0.0) { break; }
    }
    return coverage;
}

fn canvas_gradient(in: VsOut) -> vec4<f32> {
    let t = clamp(in.normal_uv.x, 0.0, 1.0);
    return mix(in.normal_uv_clamp, in.tangent_basis, select(t, 1.0 - t, (in.normal_params.z & 2u) != 0u));
}

fn mask_color(in: VsOut) -> vec4<f32> {
    if (any(in.position.xy < in.clip_edges.xy) || any(in.position.xy >= in.clip_edges.zw)) {
        discard;
    }
    let sprite = sample_sprite(in, vec2<f32>(0.0), vec2<f32>(0.0), true);
    let alpha_cutoff = bitcast<f32>(in.normal_params.w);
    if (!(sprite.a > 0.0 && sprite.a >= alpha_cutoff)) {
        discard;
    }
    var color = in.color * sprite;
    if ((in.filter_light & CANVAS_GRADIENT) != 0u) {
        color *= canvas_gradient(in);
    }
    return vec4<f32>(select(color.rgb, linear_to_srgb(color.rgb), encode_srgb), color.a);
}

@fragment
fn fs_mask(in: VsOut) -> @location(0) vec4<f32> {
    return mask_color(in);
}

@fragment
fn fs_mask_soft(in: VsOut) -> @location(0) vec4<f32> {
    // Stencil acceptance is decided by mask_color from the original sprite alpha.
    let color = mask_color(in);
    return vec4<f32>(color.rgb, color.a * soft_clip_coverage(in));
}

fn median3(a: f32, b: f32, c: f32) -> f32 {
    return max(min(a, b), min(max(a, b), c));
}

fn quad_color(in: VsOut) -> vec4<f32> {
    let normal_dx = dpdx(in.normal_uv);
    let normal_dy = dpdy(in.normal_uv);
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    if ((in.filter_light & MASK_COLOR) != 0u) {
        return mask_color(in);
    }
    if (any(in.position.xy < in.clip_edges.xy) || any(in.position.xy >= in.clip_edges.zw)) {
        discard;
    }
    var color = in.color;
    if (in.kind == 1u) {
        let texel = sample_sprite(in, uv_dx, uv_dy, false);
        if ((in.filter_light & ALPHA_PREVIEW) != 0u) {
            // Alpha is linear coverage. Present 128/255 as display gray 128
            // even when the render target applies the sRGB transfer function.
            color *= vec4<f32>(srgb_to_linear(vec3<f32>(texel.a)), 1.0);
        } else {
            color *= texel;
        }
    } else if (in.kind == 2u) {
        let glyph = textureSampleLevel(glyph_atlas, linear_clamp, in.uv, 0.0);
        color *= vec4<f32>(srgb_to_linear(glyph.rgb), glyph.a);
    } else if (in.kind == 3u) {
        let edge = min(in.corner, 1.0 - in.corner);
        let along_edge = select(in.corner.x, in.corner.y, edge.x < edge.y);
        if (min(edge.x, edge.y) < 0.035 && fract(along_edge * 12.0) < 0.65) {
            color = vec4<f32>(1.0, 0.0, 1.0, color.a);
        } else {
            let cell = vec2<u32>(in.corner * 8.0);
            let magenta = select(0.045, 1.0, ((cell.x + cell.y) & 1u) == 0u);
            color = vec4<f32>(magenta, 0.0, magenta, 0.85 * color.a);
        }
    } else if (in.kind == 4u) {
        color.a *= textureSampleLevel(canvas_coverage, linear_clamp, clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw), 0.0).r;
    } else if (in.kind == 5u) {
        color.a *= textureSampleLevel(canvas_outline, linear_clamp, clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw), 0.0).r;
    } else if (in.kind == 6u) {
        color = mix(in.color, in.normal_uv_clamp, in.corner.x);
    } else if (in.kind == 8u) {
        let atlas_dims = vec2<f32>(textureDimensions(glyph_atlas));
        let texel_deriv = max(
            vec2<f32>(
                length(vec2<f32>(uv_dx.x, uv_dy.x)),
                length(vec2<f32>(uv_dx.y, uv_dy.y)),
            ) * atlas_dims,
            vec2<f32>(1e-5),
        );
        let screen_px_range = max(in.rect_size_radius.x / max(texel_deriv.x, texel_deriv.y), 1.0);
        let dilation = in.rect_size_radius.y;
        let edge_softness = in.rect_size_radius.z;
        let outline_color = in.normal_uv_clamp;
        let shadow_color = in.tangent_basis;
        let outline_width_sdf = bitcast<f32>(in.normal_params.x);
        let shadow_softness_sdf = bitcast<f32>(in.normal_params.y);
        let shadow_uv_offset = vec2<f32>(bitcast<f32>(in.normal_params.z), bitcast<f32>(in.normal_params.w));

        let px_range = max(in.rect_size_radius.x, 1e-4);
        let clamped_uv = clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw);
        let uv_out = max(max(in.uv_clamp.xy - in.uv, in.uv - in.uv_clamp.zw), vec2<f32>(0.0));
        let outside_sd = length(uv_out * atlas_dims) / px_range;
        let msdf = textureSampleLevel(glyph_atlas, linear_clamp, clamped_uv, 0.0);
        let raw_med = median3(msdf.r, msdf.g, msdf.b);
        let sd_sharp = raw_med - 0.5 - outside_sd + dilation;
        let aa = max(0.5 / screen_px_range + max(edge_softness, 0.0), 1e-4);
        let eff_outline = select(0.0, max(outline_width_sdf, 0.0), outline_color.a > 0.0);
        let fg_floor = smoothstep(0.0, 2.0 / 255.0, raw_med);
        let face_a = smoothstep(-aa, aa, sd_sharp) * fg_floor * in.color.a;
        var accum_rgb = in.color.rgb * face_a;
        var accum_a = face_a;

        if (eff_outline > 0.0 && outline_color.a > 0.0) {
            let out_a = smoothstep(-aa, aa, sd_sharp + eff_outline) * fg_floor * outline_color.a;
            let inv_face = 1.0 - accum_a;
            accum_rgb += outline_color.rgb * out_a * inv_face;
            accum_a += out_a * inv_face;
        }
        if (shadow_color.a > 0.0) {
            let sh_raw_uv = in.uv - shadow_uv_offset;
            let sh_clamped = clamp(sh_raw_uv, in.uv_clamp.xy, in.uv_clamp.zw);
            let sh_uv_out = max(max(in.uv_clamp.xy - sh_raw_uv, sh_raw_uv - in.uv_clamp.zw), vec2<f32>(0.0));
            let sh_outside_sd = length(sh_uv_out * atlas_dims) / px_range;
            let msdf_sh = textureSampleLevel(glyph_atlas, linear_clamp, sh_clamped, 0.0);
            let sd_sh = msdf_sh.a - 0.5 - sh_outside_sd + dilation + eff_outline;
            let sh_aa = max(aa, max(shadow_softness_sdf, 0.0));
            let sh_floor = smoothstep(0.0, 2.0 / 255.0, msdf_sh.a);
            let sh_a = smoothstep(-sh_aa, sh_aa, sd_sh) * sh_floor * shadow_color.a;
            let inv_fg = 1.0 - accum_a;
            accum_rgb += shadow_color.rgb * sh_a * inv_fg;
            accum_a += sh_a * inv_fg;
        }
        let out_rgb = select(vec3<f32>(0.0), accum_rgb / max(accum_a, 1e-5), accum_a > 1e-5);
        color = vec4<f32>(out_rgb, accum_a);
    } else if (in.rect_size_radius.z > 0.0) {
        let half_size = in.rect_size_radius.xy * 0.5;
        let radius = min(in.rect_size_radius.z, min(half_size.x, half_size.y));
        let delta = abs((in.corner - 0.5) * in.rect_size_radius.xy) - half_size + radius;
        let distance = length(max(delta, vec2<f32>(0.0))) + min(max(delta.x, delta.y), 0.0) - radius;
        color.a *= 1.0 - smoothstep(-0.5, 0.5, distance);
    }
    if ((in.filter_light & CANVAS_GRADIENT) != 0u) {
        color *= canvas_gradient(in);
    }
    if ((in.filter_light & 0x100u) != 0u && in.kind != 3u) {
        color = vec4<f32>(color.rgb * light_energy(in, normal_dx, normal_dy), color.a);
    }
    if ((in.filter_light & 0x200u) != 0u) {
        return vec4<f32>(1.0, 1.0, 1.0, color.a);
    }
    return vec4<f32>(select(color.rgb, linear_to_srgb(color.rgb), encode_srgb), color.a);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return quad_color(in);
}

@fragment
fn fs_main_soft(in: VsOut) -> @location(0) vec4<f32> {
    // Ordered Canvas uses straight-alpha blending, including the final effect layers.
    let color = quad_color(in);
    return vec4<f32>(color.rgb, color.a * soft_clip_coverage(in));
}
