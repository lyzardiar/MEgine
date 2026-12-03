override encode_srgb: bool = true;
@group(0) @binding(0) var source: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // SwANGLE can drop the triangle when its corners are loaded from a local array.
    return vec4(select(-1.0, 3.0, index == 1u), select(-1.0, 3.0, index == 2u), 0.0, 1.0);
}

@fragment fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let linear = textureLoad(source, vec2<i32>(position.xy), 0).rgb;
    if !encode_srgb { return vec4(linear, 1.0); }
    let encoded = select(12.92 * linear, 1.055 * pow(max(linear, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, linear > vec3(0.0031308));
    return vec4(encoded, 1.0);
}
