use super::{Invocation, Snapshot, StagedOp};
use me_project::frame_pacing::MAX_TARGET_FRAME_RATE;
use rquickjs::{Ctx, IntoJs, Value};
use std::cell::RefCell;

pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, snapshot: &Snapshot, op: &str, value: Value<'js>) -> rquickjs::Result<Value<'js>> {
    let mut current = current.borrow_mut();
    let invocation = current.as_mut().expect("active invocation");
    let reading = matches!(op, "getTargetFrameRate" | "getVSync");
    let Some(mut settings) = invocation.ops.iter().rev().find_map(|op| match op {
        StagedOp::FramePacing(settings) => Some(*settings),
        _ => None,
    }).or(snapshot.frame_pacing) else {
        return if reading { Ok(Value::new_null(ctx.clone())) } else { false.into_js(ctx) };
    };
    match op {
        "getTargetFrameRate" => return settings.target_frame_rate.map_or_else(|| Ok(Value::new_null(ctx.clone())), |rate| rate.into_js(ctx)),
        "getVSync" => return settings.vsync.into_js(ctx),
        "setTargetFrameRate" => {
            settings.target_frame_rate = if value.is_null() { None } else {
                let Some(rate) = value.as_number().filter(|rate| (1.0..=f64::from(MAX_TARGET_FRAME_RATE)).contains(rate) && rate.fract() == 0.0) else {
                    return false.into_js(ctx);
                };
                Some(rate as u32)
            };
        }
        "setVSync" => {
            let Some(vsync) = value.as_bool() else { return false.into_js(ctx); };
            settings.vsync = vsync;
        }
        _ => return false.into_js(ctx),
    }
    if invocation.reload.is_some() { return false.into_js(ctx); }
    invocation.ops.push(StagedOp::FramePacing(settings));
    true.into_js(ctx)
}
