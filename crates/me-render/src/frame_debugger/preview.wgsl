struct PreviewUniforms {
    size: vec2f,
    depth_range: vec2f,
    depth_planes: vec2f,
    exposure: f32,
    channel: u32,
};

@group(0) @binding(0) var<uniform> preview: PreviewUniforms;
@group(0) @binding(1) var color_source: texture_2d<f32>;
@group(0) @binding(2) var depth_source: texture_depth_2d;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn source_pixel(position: vec2f, dimensions: vec2u) -> vec2i {
    // Position is already at the center of the destination texel.
    return vec2i(min(vec2u(position * vec2f(dimensions) / preview.size), dimensions - vec2u(1u)));
}

@fragment
fn fs_color(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = source_pixel(position.xy, textureDimensions(color_source));
    let color = textureLoad(color_source, pixel, 0);
    let rgb = color.rgb * exp2(preview.exposure);
    // Sampling an sRGB view decodes RGB. The sRGB target encodes RGB once on write.
    switch preview.channel {
        case 1u: { return vec4f(rgb, 1.0); }
        case 2u: { return vec4f(vec3f(rgb.r), 1.0); }
        case 3u: { return vec4f(vec3f(rgb.g), 1.0); }
        case 4u: { return vec4f(vec3f(rgb.b), 1.0); }
        case 5u: { return vec4f(vec3f(color.a), 1.0); }
        default: { return vec4f(rgb, color.a); }
    }
}

@fragment
fn fs_depth(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = source_pixel(position.xy, textureDimensions(depth_source));
    var depth = textureLoad(depth_source, pixel, 0);
    let near = preview.depth_planes.x;
    let far = preview.depth_planes.y;
    if near > 0.0 {
        // Perspective distance normalized so the captured near/far map to 0/1.
        depth = depth * near / mix(far, near, depth);
    }
    let gray = clamp((depth - preview.depth_range.x) / (preview.depth_range.y - preview.depth_range.x), 0.0, 1.0);
    return vec4f(vec3f(gray), 1.0);
}
