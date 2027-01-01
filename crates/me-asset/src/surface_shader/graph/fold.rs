//! Compile-time constant folding for pure surface graph expressions.
use super::Kind;

#[derive(Clone, Copy, Debug)]
pub(super) enum ConstVal {
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Bool(bool),
}

impl ConstVal {
    pub(super) fn to_wgsl(self) -> String {
        match self {
            Self::Float(v) => format!("{}f", finite_or_zero(v)),
            Self::Vec2([x, y]) => format!("vec2<f32>({}f, {}f)", finite_or_zero(x), finite_or_zero(y)),
            Self::Vec3([x, y, z]) => {
                format!("vec3<f32>({}f, {}f, {}f)", finite_or_zero(x), finite_or_zero(y), finite_or_zero(z))
            }
            Self::Vec4([x, y, z, w]) => format!(
                "vec4<f32>({}f, {}f, {}f, {}f)",
                finite_or_zero(x), finite_or_zero(y), finite_or_zero(z), finite_or_zero(w)
            ),
            Self::Bool(b) => if b { "true".into() } else { "false".into() },
        }
    }

    pub(super) fn as_f32(self) -> Option<f32> {
        match self {
            Self::Float(v) => Some(v),
            _ => None,
        }
    }

    pub(super) fn as_vec3(self) -> Option<[f32; 3]> {
        match self {
            Self::Vec3(v) => Some(v),
            _ => None,
        }
    }
}

fn finite_or_zero(v: f32) -> String {
    let c = if v.is_finite() { v } else { 0.0 };
    if c == 0.0 { "0e0".into() } else { format!("{c:e}") }
}

fn finite_f(v: f32) -> Option<ConstVal> {
    v.is_finite().then_some(ConstVal::Float(v))
}

fn finite_v3(v: [f32; 3]) -> Option<ConstVal> {
    v.iter().all(|x| x.is_finite()).then_some(ConstVal::Vec3(v))
}

/// Attempt to constant-fold a node given optional constant values of its inputs.
/// Only active on v4/non-legacy emission so legacy v1/v2/v3 byte output remains untouched.
pub(super) fn try_fold(kind: &Kind, inputs: &[Option<ConstVal>]) -> Option<ConstVal> {
    let f = |i: usize| inputs.get(i).copied().flatten().and_then(ConstVal::as_f32);
    let v3 = |i: usize| inputs.get(i).copied().flatten().and_then(ConstVal::as_vec3);

    match kind {
        Kind::Add => finite_f(f(0)? + f(1)?),
        Kind::Subtract => finite_f(f(0)? - f(1)?),
        Kind::Multiply => finite_f(f(0)? * f(1)?),
        Kind::Divide => {
            let b = f(1)?;
            if b.abs() < 1e-12 { None } else { finite_f(f(0)? / b) }
        }
        Kind::Power => {
            let a = f(0)?;
            let b = f(1)?;
            if a < 0.0 { None } else { finite_f(a.powf(b)) }
        }
        Kind::OneMinus => finite_f(1.0 - f(0)?),
        Kind::Saturate => finite_f(f(0)?.clamp(0.0, 1.0)),
        Kind::Negate => finite_f(-f(0)?),
        Kind::Abs => finite_f(f(0)?.abs()),
        Kind::Sign => {
            let x = f(0)?;
            finite_f(if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 })
        }
        Kind::Floor => finite_f(f(0)?.floor()),
        Kind::Ceil => finite_f(f(0)?.ceil()),
        Kind::Round => finite_f(f(0)?.round()),
        Kind::Fract => finite_f(f(0)?.fract().rem_euclid(1.0)),
        Kind::Sqrt => {
            let a = f(0)?;
            (a >= 0.0).then(|| a.sqrt()).and_then(finite_f)
        }
        Kind::Sin => finite_f(f(0)?.sin()),
        Kind::Cos => finite_f(f(0)?.cos()),
        Kind::Tan => finite_f(f(0)?.tan()),
        Kind::Exp => finite_f(f(0)?.exp()),
        Kind::Log2 => {
            let a = f(0)?;
            (a > 0.0).then(|| a.log2()).and_then(finite_f)
        }
        Kind::Atan2 => finite_f(f(0)?.atan2(f(1)?)),
        Kind::Min => finite_f(f(0)?.min(f(1)?)),
        Kind::Max => finite_f(f(0)?.max(f(1)?)),
        Kind::Modulo => {
            let a = f(0)?;
            let b = f(1)?;
            if b.abs() < 1e-12 { None } else { finite_f(a - b * (a / b).floor()) }
        }
        Kind::Clamp => {
            let (v, lo, hi) = (f(0)?, f(1)?, f(2)?);
            (lo <= hi).then(|| v.clamp(lo, hi)).and_then(finite_f)
        }
        Kind::Lerp => {
            let (a, b, t) = (f(0)?, f(1)?, f(2)?);
            finite_f(a + (b - a) * t)
        }
        Kind::Step => finite_f(if f(1)? >= f(0)? { 1.0 } else { 0.0 }),
        Kind::AddRgb => {
            let (a, b) = (v3(0)?, v3(1)?);
            finite_v3([a[0] + b[0], a[1] + b[1], a[2] + b[2]])
        }
        Kind::MultiplyRgb => {
            let (a, b) = (v3(0)?, v3(1)?);
            finite_v3([a[0] * b[0], a[1] * b[1], a[2] * b[2]])
        }
        Kind::Scale => {
            let (a, s) = (v3(0)?, f(1)?);
            finite_v3([a[0] * s, a[1] * s, a[2] * s])
        }
        Kind::Mix => {
            let (a, b, t) = (v3(0)?, v3(1)?, f(2)?);
            finite_v3([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ])
        }
        Kind::Vec2 => {
            let (x, y) = (f(0)?, f(1)?);
            (x.is_finite() && y.is_finite()).then_some(ConstVal::Vec2([x, y]))
        }
        Kind::Rgb | Kind::Vec3 => finite_v3([f(0)?, f(1)?, f(2)?]),
        Kind::Vec4 => {
            let (x, y, z, w) = (f(0)?, f(1)?, f(2)?, f(3)?);
            [x, y, z, w].iter().all(|v| v.is_finite()).then_some(ConstVal::Vec4([x, y, z, w]))
        }
        Kind::Dot => {
            let (a, b) = (v3(0)?, v3(1)?);
            finite_f(a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
        }
        Kind::Luminance => {
            let c = v3(0)?;
            finite_f(c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722)
        }
        _ => None,
    }
}
