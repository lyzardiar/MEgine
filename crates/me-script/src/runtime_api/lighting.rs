//! 2D lighting parameter validation shared by native QuickJS and web dispatch.

#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, Value};

pub(crate) fn validate_light_spot_angles_2d(inner: f64, outer: f64) -> Option<(f32, f32)> {
    ((0.0..=360.0).contains(&inner) && (1.0..=360.0).contains(&outer) && inner <= outer)
        .then_some((inner as f32, outer as f32))
}

pub(crate) fn validate_light_shadow_softness_2d(value: f64) -> Option<f32> {
    (0.0..=2.0).contains(&value).then_some(value as f32)
}

pub(crate) fn validate_light_height_2d(value: f64) -> Option<f32> {
    (0.05..=256.0).contains(&value).then_some(value as f32)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_light_spot_angles_2d<'js>(
    ctx: &Ctx<'js>,
    value: Value<'js>,
) -> rquickjs::Result<(f32, f32)> {
    let settings = value
        .as_object()
        .ok_or_else(|| Exception::throw_type(ctx, "expected { innerAngleDeg, outerAngleDeg }"))?;
    let inner = settings
        .get::<_, Value>("innerAngleDeg")?
        .as_number()
        .ok_or_else(|| Exception::throw_type(ctx, "expected a numeric innerAngleDeg"))?;
    let outer = settings
        .get::<_, Value>("outerAngleDeg")?
        .as_number()
        .ok_or_else(|| Exception::throw_type(ctx, "expected a numeric outerAngleDeg"))?;
    validate_light_spot_angles_2d(inner, outer).ok_or_else(|| {
        Exception::throw_range(
            ctx,
            "spot light angles require inner in [0, 360], outer in [1, 360], and inner <= outer",
        )
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_light_scalar_2d<'js>(
    ctx: &Ctx<'js>,
    value: Value<'js>,
    validate: fn(f64) -> Option<f32>,
) -> rquickjs::Result<f32> {
    let number = value
        .as_number()
        .ok_or_else(|| Exception::throw_type(ctx, "expected a number"))?;
    validate(number).ok_or_else(|| Exception::throw_range(ctx, "runtime number out of range"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spot_angles_validate_bounds_order_and_finiteness() {
        assert_eq!(validate_light_spot_angles_2d(0.0, 1.0), Some((0.0, 1.0)));
        assert_eq!(validate_light_spot_angles_2d(45.0, 45.0), Some((45.0, 45.0)));
        assert_eq!(validate_light_spot_angles_2d(360.0, 360.0), Some((360.0, 360.0)));
        assert_eq!(validate_light_spot_angles_2d(-0.01, 45.0), None);
        assert_eq!(validate_light_spot_angles_2d(0.0, 0.99), None);
        assert_eq!(validate_light_spot_angles_2d(0.0, 360.0001), None);
        assert_eq!(validate_light_spot_angles_2d(60.0, 30.0), None);
        assert_eq!(validate_light_spot_angles_2d(f64::NAN, 45.0), None);
        assert_eq!(validate_light_spot_angles_2d(10.0, f64::NAN), None);
        assert_eq!(validate_light_spot_angles_2d(10.0, f64::INFINITY), None);
    }

    #[test]
    fn shadow_softness_and_height_validate_ranges_and_finiteness() {
        assert_eq!(validate_light_shadow_softness_2d(0.0), Some(0.0));
        assert_eq!(validate_light_shadow_softness_2d(1.25), Some(1.25));
        assert_eq!(validate_light_shadow_softness_2d(2.0), Some(2.0));
        assert_eq!(validate_light_shadow_softness_2d(-0.01), None);
        assert_eq!(validate_light_shadow_softness_2d(2.0001), None);
        assert_eq!(validate_light_shadow_softness_2d(f64::NAN), None);
        assert_eq!(validate_light_shadow_softness_2d(f64::INFINITY), None);

        assert_eq!(validate_light_height_2d(0.05), Some(0.05));
        assert_eq!(validate_light_height_2d(12.5), Some(12.5));
        assert_eq!(validate_light_height_2d(256.0), Some(256.0));
        assert_eq!(validate_light_height_2d(0.0499999), None);
        assert_eq!(validate_light_height_2d(256.0001), None);
        assert_eq!(validate_light_height_2d(f64::NAN), None);
        assert_eq!(validate_light_height_2d(f64::NEG_INFINITY), None);
    }
}
