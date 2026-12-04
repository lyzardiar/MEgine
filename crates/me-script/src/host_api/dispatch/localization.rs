//! QuickJS localization requests participate in the existing host transaction.

use super::{Invocation, MAX_TEXT_BYTES, Snapshot, StagedOp, parse_target};
use crate::localization_api::{BindingWrite, Param};
use me_asset::string_table::{valid_entry_key, valid_param_name};
use me_ecs::Entity;
use rquickjs::{Array, Ctx, Exception, FromJs, IntoJs, Object, Value};
use std::{cell::RefCell, collections::BTreeMap};

pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, op: &str, a: Value<'js>, b: Option<Value<'js>>, c: Option<Value<'js>>, entity: Option<Entity>, snapshot: &Snapshot) -> rquickjs::Result<Value<'js>> {
    let language = &snapshot.language;
    let pending_locale = || current.borrow().as_ref().and_then(|invocation| invocation.ops.iter().rev().find_map(|op| match op {
        StagedOp::Locale(tag) => language.catalog.normalize_supported_locale(tag),
        _ => None,
    })).unwrap_or_else(|| language.locale.clone());
    match op {
        "localization.getLocale" => pending_locale().into_js(ctx),
        "localization.getSupportedLocales" => {
            let result = Array::new(ctx.clone())?;
            for (index, tag) in language.catalog.settings.supported_locales.iter().enumerate() { result.set(index, tag.as_str())?; }
            Ok(result.into_value())
        }
        "localization.setLocale" => {
            if !snapshot.localization_available { return false.into_js(ctx); }
            let tag = String::from_js(ctx, a)?;
            let normalized = language.catalog.normalize_supported_locale(&tag);
            let valid = normalized.is_some();
            let request = normalized.unwrap_or_else(|| if tag.len() > MAX_TEXT_BYTES { "<oversized locale tag>".into() } else { tag });
            current.borrow_mut().as_mut().unwrap().ops.push(StagedOp::Locale(request));
            valid.into_js(ctx)
        }
        "localization.resolve" => {
            let key = String::from_js(ctx, a)?;
            let params = parameters(ctx, b)?;
            let result = language.catalog.resolve(&pending_locale(), None, None, &key, "", |name| params.get(name).cloned());
            let text = result.text.clone();
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().unwrap();
            if invocation.reload.is_none() && (result.level == 5 || (result.level == 4 && tracing::enabled!(tracing::Level::DEBUG)) || !result.missing_params.is_empty() || !result.nonfinite_params.is_empty()) {
                invocation.ops.push(StagedOp::LocalizationDiagnostic(Box::new(result)));
            }
            text.into_js(ctx)
        }
        _ => {
            let parsed = parse_target(ctx, a, entity).and_then(|target| binding_write(ctx, op, b, c).map(|write| (target, write)));
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().unwrap();
            let (target, write) = parsed.inspect_err(|_| { invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}")); })?;
            if let Some(target) = target.filter(|target| snapshot.entities.get(target).is_some_and(|entity| entity.localizable)) {
                invocation.ops.push(StagedOp::LocalizedText(target, write));
            }
            Ok(Value::new_undefined(ctx.clone()))
        }
    }
}

fn binding_write<'js>(ctx: &Ctx<'js>, op: &str, a: Option<Value<'js>>, b: Option<Value<'js>>) -> rquickjs::Result<BindingWrite> {
    let a = a.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
    match op {
        "uiText.setLocalizationKey" => {
            let key = String::from_js(ctx, a)?;
            if !key.is_empty() && !valid_entry_key(&key) { return Err(Exception::throw_type(ctx, "invalid localization key")); }
            Ok(BindingWrite::Key(key))
        }
        "uiText.setLocalizationParam" => {
            let name = String::from_js(ctx, a)?;
            if !valid_param_name(&name) { return Err(Exception::throw_type(ctx, "invalid localization parameter name")); }
            let value = b.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
            Ok(BindingWrite::Param(name, param(ctx, value)?))
        }
        "uiText.clearLocalizationParams" => Ok(BindingWrite::ClearParams),
        _ => Err(Exception::throw_type(ctx, "unknown UiText localization operation")),
    }
}

fn parameters<'js>(ctx: &Ctx<'js>, value: Option<Value<'js>>) -> rquickjs::Result<BTreeMap<String, Param>> {
    let mut params = BTreeMap::new();
    if let Some(value) = value.filter(|value| !value.is_undefined() && !value.is_null()) {
        let object = Object::from_js(ctx, value)?;
        for pair in object.props::<String, Value>() {
            let (name, value) = pair?;
            if valid_param_name(&name) { params.insert(name, param(ctx, value)?); }
        }
    }
    Ok(params)
}

fn param<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Param> {
    if value.is_string() { return String::from_js(ctx, value).map(|text| Param::Text(crate::host_api::truncate_utf8(text, MAX_TEXT_BYTES))); }
    if let Some(value) = value.as_number() {
        if value.fract() == 0.0 && value >= i64::MIN as f64 && value < -(i64::MIN as f64) { return Ok(Param::Int(value as i64)); }
        return Ok(Param::Float { value, precision: 6 });
    }
    Err(Exception::throw_type(ctx, "localization parameters must be strings or numbers"))
}
