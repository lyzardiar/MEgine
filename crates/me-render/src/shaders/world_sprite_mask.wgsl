struct MaskUniform {
    view_proj: mat4x4<f32>,
    origin: vec4<f32>,
    x: vec4<f32>,
    y: vec4<f32>,
    rect: vec4<f32>,
    options: vec4<f32>,
};
@group(0) @binding(0) var<uniform> mask: MaskUniform;
@group(0) @binding(1) var alpha_page: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;

struct MaskVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) texel: vec2<f32>,
};

@vertex
fn vs_mask(@builtin(vertex_index) vertex: u32) -> MaskVertex {
    let corner = vec2<f32>(f32(vertex & 1u), f32(vertex >> 1u));
    let uv = select(corner, 1.0 - corner, mask.options.yz != vec2<f32>(0.0));
    return MaskVertex(mask.view_proj * (mask.origin + mask.x * corner.x + mask.y * corner.y), uv * mask.rect.zw);
}

@fragment
fn fs_mask(in: MaskVertex) -> @location(0) f32 {
    let local = clamp(in.texel, vec2<f32>(0.5), mask.rect.zw - 0.5);
    var alpha: f32;
    if mask.options.w != 0.0 {
        alpha = textureLoad(alpha_page, vec2<i32>(floor(local) + mask.rect.xy), 0).r;
    } else {
        alpha = textureSampleLevel(alpha_page, linear_clamp, (local + mask.rect.xy) / vec2<f32>(textureDimensions(alpha_page)), 0.0).r;
    }
    if (!(alpha > 0.0 && alpha >= mask.options.x)) { discard; }
    return 1.0;
}
