struct Uniforms { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var sprite_tex: texture_2d<f32>;
@group(1) @binding(2) var linear_clamp: sampler;
@group(1) @binding(3) var nearest_clamp: sampler;
@group(2) @binding(0) var glyph_atlas: texture_2d<f32>;
@group(2) @binding(1) var lightmap_tex: texture_2d_array<f32>;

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
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) clip_edges: vec4<f32>,
    @location(4) @interpolate(flat) rect_size_radius: vec3<f32>,
    @location(5) @interpolate(flat) kind: u32,
    @location(6) @interpolate(flat) texture_slot: u32,
    @location(7) @interpolate(flat) filter_light: u32,
    @location(8) @interpolate(flat) uv_clamp: vec4<f32>,
};

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    let c = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn quad_output(position: vec4<f32>, corner: vec2<f32>, quad: QuadMaterial, linear_tint: bool) -> VsOut {
    var out: VsOut;
    out.position = position;
    out.uv = mix(quad.uv_rect.xy, quad.uv_rect.zw, corner);
    out.corner = corner;
    out.color = vec4<f32>(select(srgb_to_linear(quad.color.rgb), quad.color.rgb, linear_tint), clamp(quad.color.a, 0.0, 1.0));
    out.clip_edges = quad.clip_edges;
    out.rect_size_radius = quad.rect_size_radius;
    out.kind = quad.kind_texture_filter.x;
    out.texture_slot = quad.kind_texture_filter.y;
    out.filter_light = quad.kind_texture_filter.z;
    out.uv_clamp = quad.uv_clamp;
    return out;
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, geometry: QuadGeometry, quad: QuadMaterial) -> VsOut {
    let corner = vec2<f32>(f32(vid & 1u), f32(vid >> 1u));
    let world = geometry.origin + geometry.axis_x * corner.x + geometry.axis_y * corner.y;
    return quad_output(u.view_proj * vec4<f32>(world, 1.0), corner, quad, false);
}

@vertex
fn vs_projected(@builtin(vertex_index) vid: u32, geometry: ProjectedGeometry, quad: QuadMaterial) -> VsOut {
    let positions = array(geometry.position_0, geometry.position_1, geometry.position_2);
    let corners = array(geometry.corner_0, geometry.corner_1, geometry.corner_2);
    return quad_output(positions[vid], corners[vid], quad, false);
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
    let quad = QuadMaterial(particle.tint, particle.uv, unclip, texel, vec3<u32>(material.x & 0xffu, material.x >> 8u, material.y), particle.uv_clamp);
    return quad_output(u.view_proj * world, corner, quad, true);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    if (any(in.position.xy < in.clip_edges.xy) || any(in.position.xy >= in.clip_edges.zw)) {
        discard;
    }
    var color = in.color;
    let filter_mode = in.filter_light & 0xffu;
    if (in.kind == 1u) {
        let sprite_uv = clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw);
        if (filter_mode == 2u) {
            let texel = vec2<i32>(floor(sprite_uv)) + vec2<i32>(in.rect_size_radius.xy);
            color *= textureLoad(sprite_tex, texel, 0);
        } else if (filter_mode == 1u) {
            color *= textureSampleGrad(sprite_tex, nearest_clamp, sprite_uv, uv_dx, uv_dy);
        } else {
            color *= textureSampleGrad(sprite_tex, linear_clamp, sprite_uv, uv_dx, uv_dy);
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
    } else if (in.rect_size_radius.z > 0.0) {
        let half_size = in.rect_size_radius.xy * 0.5;
        let radius = min(in.rect_size_radius.z, min(half_size.x, half_size.y));
        let delta = abs((in.corner - 0.5) * in.rect_size_radius.xy) - half_size + radius;
        let distance = length(max(delta, vec2<f32>(0.0))) + min(max(delta.x, delta.y), 0.0) - radius;
        color.a *= 1.0 - smoothstep(-0.5, 0.5, distance);
    }
    if ((in.filter_light & 0x100u) != 0u && in.kind != 3u) {
        let light_px = vec2<u32>(in.position.xy);
        let light_slice = (in.filter_light >> 16u) & 0xffu;
        // Out-of-range coordinates, including on the white fallback, keep the original color.
        if (all(light_px < textureDimensions(lightmap_tex)) && light_slice < textureNumLayers(lightmap_tex)) {
            let light_rgb = max(textureLoad(lightmap_tex, vec2<i32>(light_px), i32(light_slice), 0).rgb, vec3<f32>(0.0));
            color = vec4<f32>(color.rgb * light_rgb, color.a);
        }
    }
    return vec4<f32>(select(color.rgb, linear_to_srgb(color.rgb), encode_srgb), color.a);
}
