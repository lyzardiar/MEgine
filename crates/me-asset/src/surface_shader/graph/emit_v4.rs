//! Pure WGSL emitters (zero loops, zero var) for v4 procedural, UV, color, normal and logic nodes.
use super::{ColorBlendMode, CompareOp, Kind};
use std::fmt::Write;

pub(super) fn emit_v4_node<'a>(
    kind: &Kind,
    id: u32,
    scope: &str,
    get: &dyn Fn(usize) -> &'a str,
    opt: &dyn Fn(usize, &str) -> String,
    code: &mut String,
) -> Option<String> {
    let p = format!("{scope}mg{id}_");
    let expr = match kind {
        Kind::Vec3Const([x, y, z]) => format!("vec3<f32>({x:e}f, {y:e}f, {z:e}f)"),
        Kind::Vec4Const([x, y, z, w]) => format!("vec4<f32>({x:e}f, {y:e}f, {z:e}f, {w:e}f)"),
        Kind::BoolConst(b) => if *b { "true".into() } else { "false".into() },

        Kind::WorldPos => "me_world_pos".into(),
        Kind::WorldNormal => "me_world_normal".into(),
        Kind::ViewDir => "me_view_dir".into(),
        Kind::CameraPos => "me_camera_pos".into(),
        Kind::ScreenPos => "me_screen_pos".into(),
        Kind::Facing => "select(0.0f, 1.0f, me_front_facing)".into(),

        Kind::Divide => format!("({}) / select({}, 1e-6f, abs({}) < 1e-6f)", get(0), get(1), get(1)),
        Kind::Power => format!("pow(max({}, 0.0f), {})", get(0), get(1)),
        Kind::Sqrt => format!("sqrt(max({}, 0.0f))", get(0)),
        Kind::Abs => format!("abs({})", get(0)),
        Kind::Negate => format!("-({})", get(0)),
        Kind::Sign => format!("sign({})", get(0)),
        Kind::Floor => format!("floor({})", get(0)),
        Kind::Ceil => format!("ceil({})", get(0)),
        Kind::Round => format!("round({})", get(0)),
        Kind::Fract => format!("fract({})", get(0)),
        Kind::Modulo => {
            let (a, b) = (get(0), get(1));
            writeln!(code, "    let {p}b = select({b}, 1e-6f, abs({b}) < 1e-6f);").unwrap();
            format!("({a}) - {p}b * floor(({a}) / {p}b)")
        }
        Kind::Min => format!("min({}, {})", get(0), get(1)),
        Kind::Max => format!("max({}, {})", get(0), get(1)),
        Kind::Clamp => format!("clamp({}, {}, {})", get(0), get(1), get(2)),
        Kind::Lerp => format!("mix({}, {}, {})", get(0), get(1), get(2)),
        Kind::InverseLerp => {
            let (a, b, v) = (get(0), get(1), get(2));
            writeln!(code, "    let {p}d = {b} - {a};").unwrap();
            format!("clamp(({v} - {a}) / select({p}d, 1e-6f, abs({p}d) < 1e-6f), 0.0f, 1.0f)")
        }
        Kind::Smoothstep => format!("smoothstep({}, {}, {})", get(0), get(1), get(2)),
        Kind::Step => format!("step({}, {})", get(0), get(1)),
        Kind::Remap => {
            let (v, i0, i1, o0, o1) = (get(0), get(1), get(2), get(3), get(4));
            writeln!(code, "    let {p}d = {i1} - {i0};").unwrap();
            writeln!(code, "    let {p}t = clamp(({v} - {i0}) / select({p}d, 1e-6f, abs({p}d) < 1e-6f), 0.0f, 1.0f);").unwrap();
            format!("mix({o0}, {o1}, {p}t)")
        }
        Kind::Posterize => {
            writeln!(code, "    let {p}s = max({}, 1.0f);", get(1)).unwrap();
            format!("floor({} * {p}s) / {p}s", get(0))
        }
        Kind::Exp => format!("exp(clamp({}, -40.0f, 40.0f))", get(0)),
        Kind::Log2 => format!("log2(max({}, 1e-6f))", get(0)),
        Kind::Cos => format!("cos({})", get(0)),
        Kind::Tan => format!("tan({})", get(0)),
        Kind::Atan2 => format!("atan2({}, {})", get(0), get(1)),

        Kind::Vec3 => format!("vec3<f32>({}, {}, {})", get(0), get(1), get(2)),
        Kind::Vec4 => format!("vec4<f32>({}, {}, {}, {})", get(0), get(1), get(2), get(3)),
        Kind::Dot => format!("dot({}, {})", get(0), get(1)),
        Kind::Cross => format!("cross({}, {})", get(0), get(1)),
        Kind::Normalize => {
            writeln!(code, "    let {p}v = {};", get(0)).unwrap();
            format!("{p}v / max(length({p}v), 1e-6f)")
        }
        Kind::Length => format!("length({})", get(0)),
        Kind::Distance => format!("distance({}, {})", get(0), get(1)),
        Kind::Reflect => format!("reflect({}, {})", get(0), get(1)),
        Kind::Ddx => format!("dpdx({})", get(0)),
        Kind::Ddy => format!("dpdy({})", get(0)),
        Kind::Reroute(_) => get(0).to_owned(),

        Kind::RotateUv => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let angle = opt(2, "0.0f");
            writeln!(code, "    let {p}d = {uv} - {center};").unwrap();
            writeln!(code, "    let {p}s = sin({angle}); let {p}c = cos({angle});").unwrap();
            format!("vec2<f32>({p}d.x * {p}c - {p}d.y * {p}s, {p}d.x * {p}s + {p}d.y * {p}c) + {center}")
        }
        Kind::PolarCoordinates => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let r_scale = opt(2, "1.0f");
            let l_scale = opt(3, "1.0f");
            writeln!(code, "    let {p}d = {uv} - {center};").unwrap();
            format!("vec2<f32>(length({p}d) * 2.0f * {r_scale}, atan2({p}d.x, {p}d.y) * 0.15915494f * {l_scale})")
        }
        Kind::RadialShear => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let strength = opt(2, "vec2<f32>(1.0f, 1.0f)");
            let offset = opt(3, "vec2<f32>(0.0f, 0.0f)");
            writeln!(code, "    let {p}d = {uv} - {center};").unwrap();
            writeln!(code, "    let {p}k = dot({p}d, {p}d) * {strength};").unwrap();
            format!("{uv} + vec2<f32>({p}d.y * {p}k.x, -{p}d.x * {p}k.y) + {offset}")
        }
        Kind::Twirl => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let strength = opt(2, "10.0f");
            let offset = opt(3, "vec2<f32>(0.0f, 0.0f)");
            writeln!(code, "    let {p}d = {uv} - {center};").unwrap();
            writeln!(code, "    let {p}a = {strength} * length({p}d);").unwrap();
            writeln!(code, "    let {p}s = sin({p}a); let {p}c = cos({p}a);").unwrap();
            format!("vec2<f32>({p}d.x * {p}c - {p}d.y * {p}s, {p}d.x * {p}s + {p}d.y * {p}c) + {center} + {offset}")
        }
        Kind::Flipbook => {
            let uv = get(0);
            let w = opt(1, "4.0f");
            let h = opt(2, "4.0f");
            let tile = opt(3, "0.0f");
            writeln!(code, "    let {p}wh = max(vec2<f32>({w}, {h}), vec2<f32>(1.0f));").unwrap();
            writeln!(code, "    let {p}idx = floor({tile}) - {p}wh.x * {p}wh.y * floor(floor({tile}) / ({p}wh.x * {p}wh.y));").unwrap();
            writeln!(code, "    let {p}tx = {p}idx - {p}wh.x * floor({p}idx / {p}wh.x);").unwrap();
            writeln!(code, "    let {p}ty = {p}wh.y - 1.0f - floor({p}idx / {p}wh.x);").unwrap();
            format!("(fract({uv}) + vec2<f32>({p}tx, {p}ty)) / {p}wh")
        }
        Kind::Spherize => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let strength = opt(2, "1.0f");
            let offset = opt(3, "vec2<f32>(0.0f, 0.0f)");
            writeln!(code, "    let {p}d = {uv} - {center};").unwrap();
            writeln!(code, "    let {p}r = dot({p}d, {p}d);").unwrap();
            format!("{uv} + {p}d * ({p}r * {strength}) + {offset}")
        }
        Kind::ParallaxOffset => {
            let uv = get(0);
            let h = opt(1, "0.5f");
            let amp = opt(2, "0.05f");
            writeln!(code, "    let {p}vz = max(abs(me_view_dir.z), 0.1f);").unwrap();
            format!("{uv} + (me_view_dir.xy / {p}vz) * ({h} - 0.5f) * {amp}")
        }
        Kind::GradientNoise => emit_gradient_noise(code, &p, get(0), &opt(1, "8.0f")),
        Kind::Voronoi => emit_voronoi(code, &p, get(0), &opt(1, "2.0f"), &opt(2, "5.0f")),
        Kind::FbmNoise => emit_fbm(code, &p, get(0), &opt(1, "4.0f"), &opt(2, "4.0f")),
        Kind::Checkerboard => {
            let uv = get(0);
            let freq = opt(1, "vec2<f32>(4.0f, 4.0f)");
            let ca = opt(2, "vec3<f32>(0.15f, 0.15f, 0.15f)");
            let cb = opt(3, "vec3<f32>(0.85f, 0.85f, 0.85f)");
            writeln!(code, "    let {p}c = floor({uv} * {freq});").unwrap();
            writeln!(code, "    let {p}m = abs(fract(({p}c.x + {p}c.y) * 0.5f) * 2.0f);").unwrap();
            format!("mix({ca}, {cb}, vec3<f32>(step(0.5f, {p}m)))")
        }
        Kind::Brick => {
            let uv = get(0);
            let scale = opt(1, "vec2<f32>(4.0f, 8.0f)");
            let mortar = opt(2, "0.06f");
            let ca = opt(3, "vec3<f32>(0.65f, 0.25f, 0.18f)");
            let cb = opt(4, "vec3<f32>(0.50f, 0.20f, 0.14f)");
            let cm = opt(5, "vec3<f32>(0.78f, 0.76f, 0.72f)");
            writeln!(code, "    let {p}p = {uv} * {scale};").unwrap();
            writeln!(code, "    let {p}row = floor({p}p.y);").unwrap();
            writeln!(code, "    let {p}st = fract(vec2<f32>({p}p.x + 0.5f * abs(fract({p}row * 0.5f) * 2.0f), {p}p.y));").unwrap();
            writeln!(code, "    let {p}m = clamp({mortar}, 0.0f, 0.49f);").unwrap();
            writeln!(code, "    let {p}mask = step({p}m, {p}st.x) * step({p}st.x, 1.0f - {p}m) * step({p}m, {p}st.y) * step({p}st.y, 1.0f - {p}m);").unwrap();
            writeln!(code, "    let {p}id = fract(sin({p}row * 127.1f + floor({p}p.x + 0.5f * abs(fract({p}row * 0.5f) * 2.0f)) * 311.7f) * 43758.5453f);").unwrap();
            format!("mix({cm}, mix({ca}, {cb}, vec3<f32>({p}id)), vec3<f32>({p}mask))")
        }
        Kind::CircleSdf => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let radius = opt(2, "0.35f");
            format!("length({uv} - {center}) - {radius}")
        }
        Kind::RoundedRectSdf => {
            let uv = get(0);
            let center = opt(1, "vec2<f32>(0.5f, 0.5f)");
            let size = opt(2, "vec2<f32>(0.4f, 0.3f)");
            let radius = opt(3, "0.08f");
            writeln!(code, "    let {p}q = abs({uv} - {center}) - max({size} - vec2<f32>({radius}), vec2<f32>(0.0f));").unwrap();
            format!("length(max({p}q, vec2<f32>(0.0f))) + min(max({p}q.x, {p}q.y), 0.0f) - {radius}")
        }
        Kind::HsvToRgb => emit_hsv_to_rgb(code, &p, get(0)),
        Kind::RgbToHsv => emit_rgb_to_hsv(code, &p, get(0)),
        Kind::HueShift => {
            let hsv = emit_rgb_to_hsv(code, &format!("{p}r2h_"), get(0));
            writeln!(code, "    let {p}h = {hsv};").unwrap();
            let shifted = format!("vec3<f32>(fract({p}h.x + {}), {p}h.y, {p}h.z)", get(1));
            emit_hsv_to_rgb(code, &format!("{p}h2r_"), &shifted)
        }
        Kind::Saturation => {
            writeln!(code, "    let {p}c = {};", get(0)).unwrap();
            writeln!(code, "    let {p}l = dot({p}c, vec3<f32>(0.2126f, 0.7152f, 0.0722f));").unwrap();
            format!("max(mix(vec3<f32>({p}l), {p}c, vec3<f32>({})), vec3<f32>(0.0f))", get(1))
        }
        Kind::Contrast => {
            format!("max(({} - vec3<f32>(0.5f)) * {} + vec3<f32>(0.5f), vec3<f32>(0.0f))", get(0), get(1))
        }
        Kind::Luminance => format!("dot({}, vec3<f32>(0.2126f, 0.7152f, 0.0722f))", get(0)),
        Kind::BlendColor(mode) => emit_blend_color(code, &p, *mode, get(0), get(1), get(2)),
        Kind::NormalStrength => {
            writeln!(code, "    let {p}n = {} * 2.0f - vec3<f32>(1.0f);", get(0)).unwrap();
            writeln!(code, "    let {p}s = vec3<f32>({p}n.xy * {}, max({p}n.z, 0.001f));", get(1)).unwrap();
            format!("({p}s / max(length({p}s), 1e-6f)) * 0.5f + vec3<f32>(0.5f)")
        }
        Kind::NormalBlend => {
            writeln!(code, "    let {p}a = {} * 2.0f - vec3<f32>(1.0f) + vec3<f32>(0.0f, 0.0f, 1.0f);", get(0)).unwrap();
            writeln!(code, "    let {p}b = ({} * 2.0f - vec3<f32>(1.0f)) * vec3<f32>(-1.0f, -1.0f, 1.0f);", get(1)).unwrap();
            writeln!(code, "    let {p}r = {p}a * dot({p}a, {p}b) - {p}b * {p}a.z;").unwrap();
            format!("({p}r / max(length({p}r), 1e-6f)) * 0.5f + vec3<f32>(0.5f)")
        }
        Kind::NormalFromHeight => {
            writeln!(code, "    let {p}dx = dpdx({}) * {};", get(0), get(1)).unwrap();
            writeln!(code, "    let {p}dy = dpdy({}) * {};", get(0), get(1)).unwrap();
            writeln!(code, "    let {p}n = vec3<f32>(-{p}dx, -{p}dy, 1.0f);").unwrap();
            format!("({p}n / max(length({p}n), 1e-6f)) * 0.5f + vec3<f32>(0.5f)")
        }
        Kind::Branch => format!("select({}, {}, {})", get(2), get(1), get(0)),
        Kind::Compare(op) => {
            let (a, b) = (get(0), get(1));
            match op {
                CompareOp::Equal => format!("({a} == {b})"),
                CompareOp::NotEqual => format!("({a} != {b})"),
                CompareOp::Less => format!("({a} < {b})"),
                CompareOp::LessEqual => format!("({a} <= {b})"),
                CompareOp::Greater => format!("({a} > {b})"),
                CompareOp::GreaterEqual => format!("({a} >= {b})"),
            }
        }
        _ => return None,
    };
    Some(expr)
}

fn emit_gradient_noise(code: &mut String, p: &str, uv: &str, scale: &str) -> String {
    writeln!(code, "    let {p}p = {uv} * {scale};").unwrap();
    writeln!(code, "    let {p}i = floor({p}p); let {p}f = fract({p}p);").unwrap();
    writeln!(code, "    let {p}u = {p}f * {p}f * (vec2<f32>(3.0f) - 2.0f * {p}f);").unwrap();
    let corner = |tag: &str, ox: &str, oy: &str| -> String {
        format!("dot(fract(sin(vec2<f32>(dot({p}i + vec2<f32>({ox}, {oy}), vec2<f32>(127.1f, 311.7f)), dot({p}i + vec2<f32>({ox}, {oy}), vec2<f32>(269.5f, 183.3f)))) * 43758.5453f) * 2.0f - vec2<f32>(1.0f), {p}f - vec2<f32>({ox}, {oy})) /* {tag} */")
    };
    let g00 = corner("00", "0.0f", "0.0f");
    let g10 = corner("10", "1.0f", "0.0f");
    let g01 = corner("01", "0.0f", "1.0f");
    let g11 = corner("11", "1.0f", "1.0f");
    writeln!(code, "    let {p}n0 = mix({g00}, {g10}, {p}u.x);").unwrap();
    writeln!(code, "    let {p}n1 = mix({g01}, {g11}, {p}u.x);").unwrap();
    format!("mix({p}n0, {p}n1, {p}u.y) * 0.5f + 0.5f")
}

fn emit_voronoi(code: &mut String, p: &str, uv: &str, angle: &str, density: &str) -> String {
    writeln!(code, "    let {p}g = floor({uv} * {density});").unwrap();
    writeln!(code, "    let {p}f = fract({uv} * {density});").unwrap();
    let mut terms = Vec::with_capacity(9);
    for (idx, (ox, oy)) in [
        (-1, -1), (0, -1), (1, -1),
        (-1, 0), (0, 0), (1, 0),
        (-1, 1), (0, 1), (1, 1),
    ].into_iter().enumerate() {
        let name = format!("{p}d{idx}");
        writeln!(
            code,
            "    let {p}c{idx} = vec2<f32>({ox}.0f, {oy}.0f); let {p}h{idx} = fract(sin(vec2<f32>(dot({p}g + {p}c{idx}, vec2<f32>(127.1f, 311.7f)), dot({p}g + {p}c{idx}, vec2<f32>(269.5f, 183.3f)))) * 43758.5453f);"
        ).unwrap();
        writeln!(
            code,
            "    let {name} = length({p}c{idx} + vec2<f32>(sin({p}h{idx}.x * 6.28318f + {angle}), cos({p}h{idx}.y * 6.28318f + {angle})) * 0.4f + vec2<f32>(0.5f) - {p}f);"
        ).unwrap();
        terms.push(name);
    }
    let m0 = format!("min({}, min({}, {}))", terms[0], terms[1], terms[2]);
    let m1 = format!("min({}, min({}, {}))", terms[3], terms[4], terms[5]);
    let m2 = format!("min({}, min({}, {}))", terms[6], terms[7], terms[8]);
    format!("clamp(min({m0}, min({m1}, {m2})), 0.0f, 1.0f)")
}

fn emit_fbm(code: &mut String, p: &str, uv: &str, scale: &str, octaves: &str) -> String {
    writeln!(code, "    let {p}oct = clamp(round({octaves}), 1.0f, 4.0f);").unwrap();
    let mut sum_parts = Vec::new();
    let mut norm_parts = Vec::new();
    for k in 0..4usize {
        let freq = 1u32 << k;
        let amp = 0.5f32.powi(k as i32);
        let op = format!("{p}o{k}_");
        let n_expr = emit_gradient_noise(code, &op, uv, &format!("({scale} * {freq}.0f)"));
        let w = if k == 0 {
            format!("{amp:e}f")
        } else {
            format!("select(0.0f, {amp:e}f, {p}oct >= {}.5f)", k)
        };
        writeln!(code, "    let {p}w{k} = {w};").unwrap();
        sum_parts.push(format!("({n_expr}) * {p}w{k}"));
        norm_parts.push(format!("{p}w{k}"));
    }
    writeln!(code, "    let {p}norm = max({}, 1e-6f);", norm_parts.join(" + ")).unwrap();
    format!("({}) / {p}norm", sum_parts.join(" + "))
}

fn emit_hsv_to_rgb(code: &mut String, p: &str, hsv: &str) -> String {
    writeln!(code, "    let {p}hsv = {hsv};").unwrap();
    writeln!(code, "    let {p}k = vec4<f32>(1.0f, 0.6666667f, 0.3333333f, 3.0f);").unwrap();
    writeln!(code, "    let {p}p = abs(fract(vec3<f32>({p}hsv.x) + {p}k.xyz) * 6.0f - vec3<f32>({p}k.w));").unwrap();
    format!("{p}hsv.z * mix(vec3<f32>({p}k.x), clamp({p}p - vec3<f32>({p}k.x), vec3<f32>(0.0f), vec3<f32>(1.0f)), vec3<f32>({p}hsv.y))")
}

fn emit_rgb_to_hsv(code: &mut String, p: &str, rgb: &str) -> String {
    writeln!(code, "    let {p}c = {rgb};").unwrap();
    writeln!(code, "    let {p}k = vec4<f32>(0.0f, -0.3333333f, 0.6666667f, -1.0f);").unwrap();
    writeln!(code, "    let {p}a = select(vec4<f32>({p}c.bg, {p}k.wz), vec4<f32>({p}c.gb, {p}k.xy), {p}c.b < {p}c.g);").unwrap();
    writeln!(code, "    let {p}q = select(vec4<f32>({p}a.xyw, {p}c.r), vec4<f32>({p}c.r, {p}a.yzx), {p}c.r < {p}a.x);").unwrap();
    writeln!(code, "    let {p}d = {p}q.x - min({p}q.w, {p}q.y);").unwrap();
    format!("vec3<f32>(abs({p}q.z + ({p}q.w - {p}q.y) / (6.0f * {p}d + 1e-6f)), {p}d / ({p}q.x + 1e-6f), {p}q.x)")
}

fn emit_blend_color(
    code: &mut String,
    p: &str,
    mode: ColorBlendMode,
    base: &str,
    blend: &str,
    opacity: &str,
) -> String {
    writeln!(code, "    let {p}b = {base}; let {p}s = {blend};").unwrap();
    let blended = match mode {
        ColorBlendMode::Overlay => format!(
            "select(vec3<f32>(1.0f) - 2.0f * (vec3<f32>(1.0f) - {p}b) * (vec3<f32>(1.0f) - {p}s), 2.0f * {p}b * {p}s, {p}b < vec3<f32>(0.5f))"
        ),
        ColorBlendMode::Screen => format!("vec3<f32>(1.0f) - (vec3<f32>(1.0f) - {p}b) * (vec3<f32>(1.0f) - {p}s)"),
        ColorBlendMode::SoftLight => format!(
            "select({p}b + (2.0f * {p}s - vec3<f32>(1.0f)) * (sqrt(max({p}b, vec3<f32>(0.0f))) - {p}b), {p}b - (vec3<f32>(1.0f) - 2.0f * {p}s) * {p}b * (vec3<f32>(1.0f) - {p}b), {p}s < vec3<f32>(0.5f))"
        ),
        ColorBlendMode::HardLight => format!(
            "select(vec3<f32>(1.0f) - 2.0f * (vec3<f32>(1.0f) - {p}b) * (vec3<f32>(1.0f) - {p}s), 2.0f * {p}b * {p}s, {p}s < vec3<f32>(0.5f))"
        ),
        ColorBlendMode::Darken => format!("min({p}b, {p}s)"),
        ColorBlendMode::Lighten => format!("max({p}b, {p}s)"),
        ColorBlendMode::Difference => format!("abs({p}b - {p}s)"),
        ColorBlendMode::ColorBurn => format!(
            "clamp(vec3<f32>(1.0f) - (vec3<f32>(1.0f) - {p}b) / max({p}s, vec3<f32>(1e-4f)), vec3<f32>(0.0f), vec3<f32>(1.0f))"
        ),
        ColorBlendMode::ColorDodge => format!(
            "clamp({p}b / max(vec3<f32>(1.0f) - {p}s, vec3<f32>(1e-4f)), vec3<f32>(0.0f), vec3<f32>(1.0f))"
        ),
    };
    writeln!(code, "    let {p}bl = {blended};").unwrap();
    format!("mix({p}b, {p}bl, vec3<f32>(clamp({opacity}, 0.0f, 1.0f)))")
}
