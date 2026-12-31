use super::{Invocation, Snapshot, StagedOp};
use rquickjs::{Array, Ctx, Exception, IntoJs, Value};
use std::cell::RefCell;

pub(super) fn dispatch<'js>(
    ctx: &Ctx<'js>,
    current: &RefCell<Option<Invocation>>,
    snapshot: &Snapshot,
    op: &str,
    value: Value<'js>,
) -> rquickjs::Result<Value<'js>> {
    let mut current = current.borrow_mut();
    let invocation = current.as_mut().expect("active invocation");
    let staged_level = invocation.ops.iter().rev().find_map(|entry| match entry {
        StagedOp::QualityLevel(level) => Some(*level),
        _ => None,
    });
    let settings = snapshot.quality.as_ref();
    let active_level = staged_level.or_else(|| settings.map(|cfg| cfg.active_level));

    match op {
        "getLevel" => active_level.map_or_else(|| Ok(Value::new_null(ctx.clone())), |level| (level as u32).into_js(ctx)),
        "getLevelCount" => (settings.map_or(0, |cfg| cfg.presets.len()) as u32).into_js(ctx),
        "getLevelName" => {
            let Some(cfg) = settings else { return Ok(Value::new_null(ctx.clone())); };
            let index = if value.is_undefined() {
                active_level
            } else {
                parse_index(&value, cfg.presets.len())
            };
            index
                .and_then(|idx| cfg.level_name(idx))
                .map_or_else(|| Ok(Value::new_null(ctx.clone())), |name| name.into_js(ctx))
        }
        "getLevelNames" => {
            let out = Array::new(ctx.clone())?;
            if let Some(cfg) = settings {
                for (index, preset) in cfg.presets.iter().enumerate() {
                    out.set(index, preset.name.as_str())?;
                }
            }
            Ok(out.into_value())
        }
        "setLevel" => {
            let target = if let Some(number) = value.as_number() {
                Some(Ok(number))
            } else if let Some(text) = value.as_string() {
                Some(Err(text.to_string()?))
            } else {
                None
            };
            let Some(target) = target else {
                return Err(Exception::throw_type(
                    ctx,
                    "quality.setLevel expects a preset index number or name string",
                ));
            };
            if invocation.reload.is_some() {
                return false.into_js(ctx);
            }
            let Some(cfg) = settings else { return false.into_js(ctx); };
            let next = match target {
                Ok(number) => parse_index_f64(number, cfg.presets.len()),
                Err(name) => cfg.find_level_by_name(&name),
            };
            let Some(next) = next else { return false.into_js(ctx); };
            invocation.ops.push(StagedOp::QualityLevel(next));
            true.into_js(ctx)
        }
        _ => false.into_js(ctx),
    }
}

fn parse_index(value: &Value<'_>, len: usize) -> Option<usize> {
    parse_index_f64(value.as_number()?, len)
}

fn parse_index_f64(number: f64, len: usize) -> Option<usize> {
    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 || number >= len as f64 {
        return None;
    }
    Some(number as usize)
}
