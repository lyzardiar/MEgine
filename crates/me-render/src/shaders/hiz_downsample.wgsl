// Build and downsample a conservative max-reduce R32Float Hi-Z pyramid from Depth32Float.
// Odd source extents fold the final extra row/column into the last destination texel so
// integer range mapping `min(px >> level, mip_size - 1)` remains conservative for NPOT sizes.

struct DownsampleParams {
    src_size: vec2<u32>,
    dst_size: vec2<u32>,
};

@group(0) @binding(0) var src_depth: texture_depth_2d;
@group(0) @binding(1) var dst_mip: texture_storage_2d<r32float, write>;
@group(0) @binding(2) var<uniform> params: DownsampleParams;
@group(0) @binding(3) var src_hiz: texture_2d<f32>;
@group(0) @binding(4) var src_msaa_depth: texture_depth_multisampled_2d;

@compute @workgroup_size(8, 8, 1)
fn cs_from_depth(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.dst_size.x || gid.y >= params.dst_size.y) {
        return;
    }
    let sx = gid.x * 2u;
    let sy = gid.y * 2u;
    let max_x = params.src_size.x - 1u;
    let max_y = params.src_size.y - 1u;
    let x1 = min(sx + 1u, max_x);
    let y1 = min(sy + 1u, max_y);
    let extra_x = (gid.x + 1u == params.dst_size.x) && ((params.src_size.x & 1u) == 1u) && (params.src_size.x > 1u);
    let extra_y = (gid.y + 1u == params.dst_size.y) && ((params.src_size.y & 1u) == 1u) && (params.src_size.y > 1u);
    let x2 = min(sx + 2u, max_x);
    let y2 = min(sy + 2u, max_y);
    var m = max(
        max(textureLoad(src_depth, vec2<i32>(i32(sx), i32(sy)), 0), textureLoad(src_depth, vec2<i32>(i32(x1), i32(sy)), 0)),
        max(textureLoad(src_depth, vec2<i32>(i32(sx), i32(y1)), 0), textureLoad(src_depth, vec2<i32>(i32(x1), i32(y1)), 0)),
    );
    if (extra_x) {
        m = max(m, max(textureLoad(src_depth, vec2<i32>(i32(x2), i32(sy)), 0), textureLoad(src_depth, vec2<i32>(i32(x2), i32(y1)), 0)));
    }
    if (extra_y) {
        m = max(m, max(textureLoad(src_depth, vec2<i32>(i32(sx), i32(y2)), 0), textureLoad(src_depth, vec2<i32>(i32(x1), i32(y2)), 0)));
    }
    if (extra_x && extra_y) {
        m = max(m, textureLoad(src_depth, vec2<i32>(i32(x2), i32(y2)), 0));
    }
    textureStore(dst_mip, vec2<i32>(gid.xy), vec4<f32>(m, 0.0, 0.0, 1.0));
}

@compute @workgroup_size(8, 8, 1)
fn cs_from_msaa_depth(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid.xy >= params.dst_size)) {
        return;
    }
    let start = gid.xy * 2u;
    let end = select(start + 2u, params.src_size, gid.xy + 1u == params.dst_size);
    var m = 0.0;
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let px = vec2<i32>(i32(x), i32(y));
            let d01 = max(textureLoad(src_msaa_depth, px, 0), textureLoad(src_msaa_depth, px, 1));
            let d23 = max(textureLoad(src_msaa_depth, px, 2), textureLoad(src_msaa_depth, px, 3));
            m = max(m, max(d01, d23));
        }
    }
    textureStore(dst_mip, vec2<i32>(gid.xy), vec4<f32>(m, 0.0, 0.0, 1.0));
}

@compute @workgroup_size(8, 8, 1)
fn cs_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.dst_size.x || gid.y >= params.dst_size.y) {
        return;
    }
    let sx = gid.x * 2u;
    let sy = gid.y * 2u;
    let max_x = params.src_size.x - 1u;
    let max_y = params.src_size.y - 1u;
    let x1 = min(sx + 1u, max_x);
    let y1 = min(sy + 1u, max_y);
    let extra_x = (gid.x + 1u == params.dst_size.x) && ((params.src_size.x & 1u) == 1u) && (params.src_size.x > 1u);
    let extra_y = (gid.y + 1u == params.dst_size.y) && ((params.src_size.y & 1u) == 1u) && (params.src_size.y > 1u);
    let x2 = min(sx + 2u, max_x);
    let y2 = min(sy + 2u, max_y);
    var m = max(
        max(textureLoad(src_hiz, vec2<i32>(i32(sx), i32(sy)), 0).r, textureLoad(src_hiz, vec2<i32>(i32(x1), i32(sy)), 0).r),
        max(textureLoad(src_hiz, vec2<i32>(i32(sx), i32(y1)), 0).r, textureLoad(src_hiz, vec2<i32>(i32(x1), i32(y1)), 0).r),
    );
    if (extra_x) {
        m = max(m, max(textureLoad(src_hiz, vec2<i32>(i32(x2), i32(sy)), 0).r, textureLoad(src_hiz, vec2<i32>(i32(x2), i32(y1)), 0).r));
    }
    if (extra_y) {
        m = max(m, max(textureLoad(src_hiz, vec2<i32>(i32(sx), i32(y2)), 0).r, textureLoad(src_hiz, vec2<i32>(i32(x1), i32(y2)), 0).r));
    }
    if (extra_x && extra_y) {
        m = max(m, textureLoad(src_hiz, vec2<i32>(i32(x2), i32(y2)), 0).r);
    }
    textureStore(dst_mip, vec2<i32>(gid.xy), vec4<f32>(m, 0.0, 0.0, 1.0));
}
