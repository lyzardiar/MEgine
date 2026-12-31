//! Validated QuickJS commands staged until the current callback commits.

#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::canvas_target;
use me_base::FollowTransitionMode;
use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, Value};

pub enum ScriptCameraFollowCommand {
    Target { binding: Option<(Entity, u64)>, mode: Option<FollowTransitionMode> },
    Snap,
    Offset([f32; 2]),
    Bounds(Option<([f32; 2], [f32; 2])>),
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) enum CameraFollowApi { Target, Snap, Offset, Bounds }

#[cfg(not(target_arch = "wasm32"))]
impl CameraFollowApi {
    pub fn setter(op: &str) -> Option<Self> {
        match op {
            "setCameraFollowTarget" => Some(Self::Target), "snapCameraFollow" => Some(Self::Snap),
            "setCameraFollowOffset" => Some(Self::Offset), "setCameraFollowBounds" => Some(Self::Bounds),
            _ => None,
        }
    }

    pub fn parse<'js>(
        self, ctx: &Ctx<'js>, value: Value<'js>, mode: Option<Value<'js>>, camera: Option<Entity>, stable_id: impl Fn(Entity) -> Option<u64>,
    ) -> rquickjs::Result<Option<ScriptCameraFollowCommand>> {
        use ScriptCameraFollowCommand::*;
        Ok(Some(match self {
            Self::Target => {
                let mode = parse_mode(ctx, mode)?;
                let binding = if value.is_null() { None } else {
                    if value.is_undefined() { return Err(Exception::throw_type(ctx, "expected a follow target or null")); }
                    let Some(target) = canvas_target(ctx, value, None, true, true, "Camera Follow 2D")? else { return Ok(None); };
                    if Some(target) == camera { return Err(Exception::throw_range(ctx, "camera cannot follow itself")); }
                    let Some(id) = stable_id(target) else { return Ok(None); };
                    Some((target, id))
                };
                Target { binding, mode }
            }
            Self::Snap => Snap,
            Self::Offset => Offset(vector(ctx, value)?),
            Self::Bounds if value.is_null() => Bounds(None),
            Self::Bounds => {
                let (a, b) = if value.is_array() {
                    let [x0, y0, x1, y1] = vector(ctx, value)?;
                    ([x0, y0], [x1, y1])
                } else {
                    let object = value.as_object().filter(|_| !value.is_function())
                        .ok_or_else(|| Exception::throw_type(ctx, "expected camera bounds or null"))?;
                    (vector(ctx, object.get("min")?)?, vector(ctx, object.get("max")?)?)
                };
                Bounds(Some(([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])])))
            }
        }))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_mode(ctx: &Ctx<'_>, mode: Option<Value<'_>>) -> rquickjs::Result<Option<FollowTransitionMode>> {
    let Some(mode) = mode.filter(|value| !value.is_undefined()) else { return Ok(None); };
    let mode = mode.as_string().ok_or_else(|| Exception::throw_type(ctx, "expected smooth or snap"))?.to_string()?;
    match mode.as_str() {
        "smooth" => Ok(Some(FollowTransitionMode::Smooth)),
        "snap" => Ok(Some(FollowTransitionMode::Snap)),
        _ => Err(Exception::throw_type(ctx, "expected smooth or snap")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<[f32; N]> {
    let array = value.into_array().ok_or_else(|| Exception::throw_type(ctx, "expected a camera follow numeric array"))?;
    if array.len() != N { return Err(Exception::throw_range(ctx, "incorrect camera follow array length")); }
    let mut values = [0.0; N];
    for (index, coordinate) in values.iter_mut().enumerate() {
        let value: Value = array.get(index)?;
        *coordinate = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a camera follow number"))? as f32;
        if !coordinate.is_finite() { return Err(Exception::throw_range(ctx, "camera follow number must be finite")); }
    }
    Ok(values)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "virtual_camera_3d_tests.rs"]
mod virtual_camera_3d_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn camera_follow_quickjs_rejects_bad_types_nonfinite_and_out_of_range() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            for (api, js, kind) in [
                (CameraFollowApi::Offset, "[NaN, 0]", "RangeError"),
                (CameraFollowApi::Offset, "[Number.MAX_VALUE, 0]", "RangeError"),
                (CameraFollowApi::Offset, "['1', 0]", "TypeError"),
                (CameraFollowApi::Bounds, "[0, 0, 1]", "RangeError"),
                (CameraFollowApi::Bounds, "({min: [0, 0], max: [1, Infinity]})", "RangeError"),
                (CameraFollowApi::Bounds, "({min: [0, 0]})", "TypeError"),
                (CameraFollowApi::Target, "({lo: '1', hi: 0})", "TypeError"),
            ] {
                let value = ctx.eval::<Value, _>(js).unwrap();
                assert!(api.parse(&ctx, value, None, None, |_| None).is_err(), "{js}");
                let error = ctx.catch().into_object().unwrap();
                assert_eq!(error.get::<_, String>("name").unwrap(), kind);
            }
            let invalid = ctx.eval::<Value, _>("'fast'").unwrap();
            assert!(CameraFollowApi::Target.parse(&ctx, Value::new_null(ctx.clone()), Some(invalid), None, |_| None).is_err());
            assert_eq!(ctx.catch().into_object().unwrap().get::<_, String>("name").unwrap(), "TypeError");
        });
    }
}
