struct Params {
    bounds: array<vec4f, 5>,
    rgba: vec4f,
    hsv: vec4f,
    screen: vec4f,
}
@group(0) @binding(0) var<uniform> params: Params;
struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) index: u32,
}
@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Vertex {
    let uv = vec2f(f32(i & 1u), f32(i >> 1u));
    let rect = params.bounds[id];
    let ndc = (rect.xy + uv * rect.zw) / params.screen.xy * 2.0 - 1.0;
    return Vertex(vec4f(ndc.x, -ndc.y, 0.0, 1.0), uv, id);
}
fn hue(h: f32) -> vec3f {
    let p = abs(fract(vec3f(h) + vec3f(0.0, 2.0/3.0, 1.0/3.0)) * 6.0 - 3.0);
    return saturate(p - vec3f(1.0));
}
fn cursor(color: vec3f, dist: f32, px: f32) -> vec3f {
    let outline = mix(color, vec3f(0.08), 1.0 - smoothstep(px * 2.2, px * 3.2, dist));
    return mix(outline, vec3f(1.0), 1.0 - smoothstep(px * 0.9, px * 1.9, dist));
}
@fragment fn fs(v: Vertex) -> @location(0) vec4f {
    let size = params.bounds[v.index].zw;
    var color: vec3f;
    var alpha = 1.0;
    if v.index == 0u {
        let tau = 6.283185307;
        let p = v.uv - vec2f(0.5);
        let r = length(p);
        let px = 1.0 / size.x;
        let hsv = params.hsv;
        let ring = vec2f(cos(hsv.x * tau), -sin(hsv.x * tau)) * 0.44;
        let dotPos = (vec2f(hsv.y, 1.0 - hsv.z) - vec2f(0.5)) * 0.52;
        let dotDist = abs(length(p - dotPos) - 0.021);
        if r >= 0.39 {
            color = hue(atan2(-p.y, p.x) / tau);
            alpha = 1.0 - smoothstep(0.048 - px, 0.048 + px, abs(r - 0.44));
            color = cursor(color, abs(length(p - ring) - 0.038), px * 0.8);
        } else {
            let sv = saturate(p / 0.52 + vec2f(0.5));
            color = mix(vec3f(1.0), hue(hsv.x), sv.x) * (1.0 - sv.y);
            if max(abs(p.x), abs(p.y)) > 0.26 && dotDist > px * 2.4 { discard; }
            color = cursor(color, dotDist, px * 0.75);
        }
    } else {
        let ch = v.index - 1u;
        color = params.rgba.rgb;
        var value = params.rgba[ch];
        if ch == 3u {
            let tile = vec2u(v.uv * size / 5.0);
            let checker = select(0.35, 0.68, (tile.x + tile.y) % 2u == 0u);
            color = mix(vec3f(checker), color, v.uv.x);
        } else if params.hsv.w > 0.5 {
            var hsv = params.hsv.xyz;
            value = hsv[ch];
            hsv[ch] = v.uv.x;
            if ch == 0u {
                color = hue(hsv.x);
            } else {
                color = mix(vec3f(1.0), hue(hsv.x), hsv.y) * hsv.z;
            }
        } else {
            color[ch] = v.uv.x;
        }
        let center = 2.5 + value * (size.x - 5.0);
        color = cursor(color, abs(v.uv.x * size.x - center), 0.85);
    }
    if params.screen.z > 0.5 {
        color = select(pow((color + vec3f(0.055)) / 1.055, vec3f(2.4)), color / 12.92, color <= vec3f(0.04045));
    }
    return vec4f(color, alpha);
}
