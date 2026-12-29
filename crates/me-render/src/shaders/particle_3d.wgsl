@group(0) @binding(0) var sprite: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;

struct Instance {
    @location(0) origin: vec4<f32>,
    @location(1) right: vec4<f32>,
    @location(2) down: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) uv_rect: vec4<f32>,
    @location(5) uv_clamp: vec4<f32>,
    @location(6) nearest: vec3<u32>,
    @location(7) forward: vec4<f32>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) uv_clamp: vec4<f32>,
    @location(3) @interpolate(flat) nearest: vec3<u32>,
}

@vertex
fn vs_main(instance: Instance, @builtin(vertex_index) index: u32) -> VertexOut {
    let corners = array(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    let corner = corners[index];
    return VertexOut(
        (instance.origin + instance.down * corner.y) + instance.right * corner.x,
        mix(instance.uv_rect.xy, instance.uv_rect.zw, corner),
        instance.color, instance.uv_clamp, instance.nearest,
    );
}

@vertex
fn vs_mesh(instance: Instance, @location(8) position: vec3<f32>, @location(9) uv: vec2<f32>) -> VertexOut {
    return VertexOut(
        instance.origin + instance.right * position.x + instance.down * position.y + instance.forward * position.z,
        mix(instance.uv_rect.xy, instance.uv_rect.zw, uv),
        instance.color, instance.uv_clamp, instance.nearest,
    );
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let uv = clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw);
    var texel: vec4<f32>;
    if in.nearest.z != 0u {
        texel = textureLoad(sprite, vec2<i32>(floor(uv)) + vec2<i32>(in.nearest.xy), 0);
    } else {
        texel = textureSampleGrad(sprite, sprite_sampler, uv, dx, dy);
    }
    // Sprite storage handles sRGB decoding. Lifecycle RGB and alpha are already linear.
    return texel * in.color;
}
