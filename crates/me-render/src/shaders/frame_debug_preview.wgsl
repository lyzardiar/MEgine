struct PreviewUniform {
    size: vec2f,
    channel: u32,
    mode: u32,
    exposure: f32,
    range_min: f32,
    range_max: f32,
    decode_srgb: u32,
}

@group(0) @binding(0) var<uniform> preview: PreviewUniform;
@group(0) @binding(1) var color_source: texture_2d<f32>;
@group(0) @binding(2) var depth_source: texture_depth_2d;
@group(0) @binding(3) var stencil_source: texture_2d<u32>;

@vertex fn vs_main(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let corners = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
    return vec4f(corners[vertex], 0.0, 1.0);
}

fn nearest(position: vec2f, dimensions: vec2u) -> vec2i {
    return vec2i(min(vec2u(position / preview.size * vec2f(dimensions)), dimensions - vec2u(1u)));
}

@fragment fn fs_color(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let source = textureLoad(color_source, nearest(position.xy, textureDimensions(color_source)), 0);
    var rgb = source.rgb;
    if preview.decode_srgb != 0u {
        rgb = select(pow((rgb + 0.055) / 1.055, vec3f(2.4)), rgb / 12.92, rgb <= vec3f(0.04045));
    }
    rgb *= preview.exposure;
    switch preview.channel {
        case 1u: { return vec4f(rgb, 1.0); }
        case 2u: { return vec4f(vec3f(rgb.r), 1.0); }
        case 3u: { return vec4f(vec3f(rgb.g), 1.0); }
        case 4u: { return vec4f(vec3f(rgb.b), 1.0); }
        case 5u: { return vec4f(vec3f(source.a), 1.0); }
        default: { return vec4f(rgb, source.a); }
    }
}

@fragment fn fs_depth(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let z = textureLoad(depth_source, nearest(position.xy, textureDimensions(depth_source)), 0);
    let low = preview.range_min;
    let high = preview.range_max;
    var value = z;
    if preview.mode == 0u {
        value = clamp((z - low) / (high - low), 0.0, 1.0);
    } else if preview.mode == 1u {
        // Equivalent to normalizing near*far/(far-z*(far-near)) across [near, far].
        value = low * z / mix(high, low, z);
    }
    return vec4f(vec3f(value), 1.0);
}

@fragment fn fs_stencil(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let stencil = textureLoad(stencil_source, nearest(position.xy, textureDimensions(stencil_source)), 0).r;
    let gray_srgb = clamp(f32(stencil) / 8.0, 0.0, 1.0);
    let gray = select(pow((gray_srgb + 0.055) / 1.055, 2.4), gray_srgb / 12.92, gray_srgb <= 0.04045);
    return vec4f(vec3f(gray), 1.0);
}
