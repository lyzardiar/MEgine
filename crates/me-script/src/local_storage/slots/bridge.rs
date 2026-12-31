//! QuickJS and Web host-bridge adapters for `saveSlot.*` operations.

use super::{DEFAULT_SCHEMA_VERSION, MAX_THUMBNAIL_BYTES, SaveRequest, SlotError, SlotMetadata};

pub(crate) fn handles(op: &str) -> bool {
    op.starts_with("saveSlot.")
}

pub(crate) fn is_write(op: &str) -> bool {
    matches!(op, "saveSlot.save" | "saveSlot.delete")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native<'js>(
    ctx: &rquickjs::Ctx<'js>,
    raycast_scope: &crate::physics_3d::RaycastScope,
    op: &str,
    a: rquickjs::Value<'js>,
    b: rquickjs::Value<'js>,
) -> rquickjs::Result<rquickjs::Value<'js>> {
    use rquickjs::{Array, ArrayBuffer, Exception, Object, TypedArray, Value};

    let state = raycast_scope.read(|world, _| {
        let queue = world.get_resource::<crate::SceneSwitchQueue>()?;
        Some((queue.is_tearing_down(), queue.save_slots_folder()))
    }).flatten();
    let (tearing_down, folder) = state.unwrap_or((false, None));

    let error_value = |error: SlotError| -> rquickjs::Result<Value<'js>> {
        let err = Object::new(ctx.clone())?;
        err.set("code", error.code)?;
        err.set("message", error.message)?;
        let out = Object::new(ctx.clone())?;
        out.set("ok", false)?;
        out.set("error", err)?;
        Ok(out.into_value())
    };
    let meta_value = |meta: SlotMetadata| -> rquickjs::Result<Value<'js>> {
        let obj = Object::new(ctx.clone())?;
        obj.set("slot", meta.slot)?;
        obj.set("updatedAt", meta.updated_at as f64)?;
        obj.set("schemaVersion", meta.schema_version)?;
        match meta.app_version {
            Some(version) => obj.set("appVersion", version)?,
            None => obj.set("appVersion", Value::new_null(ctx.clone()))?,
        }
        obj.set("sizeBytes", meta.size_bytes as f64)?;
        obj.set("hasThumbnail", meta.has_thumbnail)?;
        obj.set("thumbnailBytes", meta.thumbnail_bytes as f64)?;
        match meta.thumbnail {
            Some(bytes) => {
                let array = TypedArray::<u8>::from_arraybuffer(ArrayBuffer::new_copy(ctx.clone(), bytes)?)?;
                obj.set("thumbnail", array)?;
            }
            None => obj.set("thumbnail", Value::new_null(ctx.clone()))?,
        }
        obj.set("checksum", meta.checksum)?;
        obj.set("recoveredFromBackup", meta.recovered_from_backup)?;
        Ok(obj.into_value())
    };

    if is_write(op) && tearing_down {
        return error_value(SlotError::new("tearingDown", "Save slots cannot be modified during scene teardown"));
    }

    match op {
        "saveSlot.list" => {
            let include_thumbnail = a.as_bool().unwrap_or(false);
            let array = Array::new(ctx.clone())?;
            let Some(folder) = folder else {
                tracing::warn!("Save slot storage is unavailable; returning empty slot list");
                return Ok(array.into_value());
            };
            match super::native::list(&folder, include_thumbnail) {
                Ok(items) => {
                    for (idx, meta) in items.into_iter().enumerate() {
                        array.set(idx, meta_value(meta)?)?;
                    }
                }
                Err(error) => tracing::warn!(code = error.code, message = %error.message, "Could not list save slots"),
            }
            Ok(array.into_value())
        }
        "saveSlot.save" => {
            let Some(folder) = folder else {
                return error_value(SlotError::new("unavailable", "Save slot storage is unavailable"));
            };
            let Some(slot) = a.as_string().and_then(|s| s.to_string().ok()) else {
                return error_value(SlotError::new("invalidSlot", "Save slot name must be a string"));
            };
            let Some(opts) = b.as_object() else {
                return error_value(SlotError::new("invalidData", "Save slot payload must be an object"));
            };
            let data_json: String = match opts.get::<_, Value>("data")?.as_string().and_then(|s| s.to_string().ok()) {
                Some(text) => text,
                None => return error_value(SlotError::new("invalidData", "Save slot data must be JSON-compatible")),
            };
            let schema_version = match opts.get::<_, Value>("schemaVersion")? {
                v if v.is_undefined() || v.is_null() => DEFAULT_SCHEMA_VERSION,
                v => match v.as_number().filter(|n| n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= f64::from(u32::MAX)) {
                    Some(n) => n as u32,
                    None => return error_value(SlotError::new("invalidData", "Save slot schemaVersion must be an unsigned 32-bit integer")),
                },
            };
            let app_version = match opts.get::<_, Value>("appVersion")? {
                v if v.is_undefined() || v.is_null() => None,
                v => match v.as_string().and_then(|s| s.to_string().ok()) {
                    Some(text) => Some(text),
                    None => return error_value(SlotError::new("invalidData", "Save slot appVersion must be a string or null")),
                },
            };
            let thumbnail = match opts.get::<_, Value>("thumbnail")? {
                v if v.is_undefined() || v.is_null() => None,
                v => {
                    // SAFETY: Single-threaded QuickJS callback; no JS executes while copying into an owned Vec.
                    let Some(bytes) = TypedArray::<u8>::from_value(v)
                        .ok()
                        .and_then(|arr| unsafe { arr.as_bytes() }.map(<[u8]>::to_vec)) else {
                        return error_value(SlotError::new("invalidData", "Save slot thumbnail must be a Uint8Array or null"));
                    };
                    if bytes.len() > MAX_THUMBNAIL_BYTES {
                        return error_value(SlotError::new("tooLarge", "Save slot thumbnail exceeds 256 KiB"));
                    }
                    Some(bytes)
                }
            };
            let request = SaveRequest { slot, data_json, schema_version, app_version, thumbnail };
            match super::native::save(&folder, request) {
                Ok(meta) => {
                    let out = Object::new(ctx.clone())?;
                    out.set("ok", true)?;
                    out.set("meta", meta_value(meta)?)?;
                    Ok(out.into_value())
                }
                Err(error) => error_value(error),
            }
        }
        "saveSlot.load" => {
            let Some(folder) = folder else {
                return error_value(SlotError::new("unavailable", "Save slot storage is unavailable"));
            };
            let Some(slot) = a.as_string().and_then(|s| s.to_string().ok()) else {
                return error_value(SlotError::new("invalidSlot", "Save slot name must be a string"));
            };
            let include_thumbnail = b.as_bool().unwrap_or(false);
            match super::native::load(&folder, &slot, include_thumbnail) {
                Ok(loaded) => {
                    let out = Object::new(ctx.clone())?;
                    out.set("ok", true)?;
                    out.set("dataJson", loaded.data_json)?;
                    out.set("meta", meta_value(loaded.meta)?)?;
                    Ok(out.into_value())
                }
                Err(error) => error_value(error),
            }
        }
        "saveSlot.delete" => {
            let Some(folder) = folder else {
                return error_value(SlotError::new("unavailable", "Save slot storage is unavailable"));
            };
            let Some(slot) = a.as_string().and_then(|s| s.to_string().ok()) else {
                return error_value(SlotError::new("invalidSlot", "Save slot name must be a string"));
            };
            match super::native::delete(&folder, &slot) {
                Ok(deleted) => {
                    let out = Object::new(ctx.clone())?;
                    out.set("ok", true)?;
                    out.set("deleted", deleted)?;
                    Ok(out.into_value())
                }
                Err(error) => error_value(error),
            }
        }
        _ => Err(Exception::throw_type(ctx, "unknown save slot operation")),
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web(
    raycast_scope: &crate::physics_3d::RaycastScope,
    op: &str,
    a: wasm_bindgen::JsValue,
    b: wasm_bindgen::JsValue,
) -> crate::web_value::JsResult<wasm_bindgen::JsValue> {
    use crate::web_value::{get, object, type_error};
    use js_sys::{Array, Uint8Array};
    use wasm_bindgen::{JsCast, JsValue};

    let tearing_down = raycast_scope
        .read(|world, _| world.get_resource::<crate::SceneSwitchQueue>().is_some_and(crate::SceneSwitchQueue::is_tearing_down))
        .unwrap_or(false);
    let error_value = |error: SlotError| {
        let err = object([("code", JsValue::from_str(error.code)), ("message", JsValue::from_str(&error.message))])?;
        object([("ok", JsValue::FALSE), ("error", err)])
    };
    let meta_value = |meta: SlotMetadata| {
        let thumb = match meta.thumbnail {
            Some(bytes) => Uint8Array::from(bytes.as_slice()).into(),
            None => JsValue::NULL,
        };
        object([
            ("slot", JsValue::from_str(&meta.slot)),
            ("updatedAt", JsValue::from_f64(meta.updated_at as f64)),
            ("schemaVersion", JsValue::from_f64(meta.schema_version as f64)),
            ("appVersion", meta.app_version.as_deref().map_or(JsValue::NULL, JsValue::from_str)),
            ("sizeBytes", JsValue::from_f64(meta.size_bytes as f64)),
            ("hasThumbnail", JsValue::from_bool(meta.has_thumbnail)),
            ("thumbnailBytes", JsValue::from_f64(meta.thumbnail_bytes as f64)),
            ("thumbnail", thumb),
            ("checksum", JsValue::from_str(&meta.checksum)),
            ("recoveredFromBackup", JsValue::from_bool(meta.recovered_from_backup)),
        ])
    };

    if is_write(op) && tearing_down {
        return error_value(SlotError::new("tearingDown", "Save slots cannot be modified during scene teardown"));
    }

    match op {
        "saveSlot.list" => {
            let include_thumbnail = a.as_bool().unwrap_or(false);
            let array = Array::new();
            match super::web::list(include_thumbnail) {
                Ok(items) => {
                    for meta in items { array.push(&meta_value(meta)?); }
                }
                Err(error) => tracing::warn!(code = error.code, message = %error.message, "Could not list browser save slots"),
            }
            Ok(array.into())
        }
        "saveSlot.save" => {
            let Some(slot) = a.as_string() else {
                return error_value(SlotError::new("invalidSlot", "Save slot name must be a string"));
            };
            if !b.is_object() || b.is_null() {
                return error_value(SlotError::new("invalidData", "Save slot payload must be an object"));
            }
            let Some(data_json) = get(&b, "data")?.as_string() else {
                return error_value(SlotError::new("invalidData", "Save slot data must be JSON-compatible"));
            };
            let version_val = get(&b, "schemaVersion")?;
            let schema_version = if version_val.is_undefined() || version_val.is_null() {
                DEFAULT_SCHEMA_VERSION
            } else if let Some(n) = version_val.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= f64::from(u32::MAX)) {
                n as u32
            } else {
                return error_value(SlotError::new("invalidData", "Save slot schemaVersion must be an unsigned 32-bit integer"));
            };
            let app_val = get(&b, "appVersion")?;
            let app_version = if app_val.is_undefined() || app_val.is_null() {
                None
            } else if let Some(text) = app_val.as_string() {
                Some(text)
            } else {
                return error_value(SlotError::new("invalidData", "Save slot appVersion must be a string or null"));
            };
            let thumb_val = get(&b, "thumbnail")?;
            let thumbnail = if thumb_val.is_undefined() || thumb_val.is_null() {
                None
            } else if let Ok(arr) = thumb_val.dyn_into::<Uint8Array>() {
                if arr.length() as usize > MAX_THUMBNAIL_BYTES {
                    return error_value(SlotError::new("tooLarge", "Save slot thumbnail exceeds 256 KiB"));
                }
                Some(arr.to_vec())
            } else {
                return error_value(SlotError::new("invalidData", "Save slot thumbnail must be a Uint8Array or null"));
            };
            match super::web::save(SaveRequest { slot, data_json, schema_version, app_version, thumbnail }) {
                Ok(meta) => object([("ok", JsValue::TRUE), ("meta", meta_value(meta)?)]),
                Err(error) => error_value(error),
            }
        }
        "saveSlot.load" => {
            let Some(slot) = a.as_string() else {
                return error_value(SlotError::new("invalidSlot", "Save slot name must be a string"));
            };
            let include_thumbnail = b.as_bool().unwrap_or(false);
            match super::web::load(&slot, include_thumbnail) {
                Ok(loaded) => object([
                    ("ok", JsValue::TRUE),
                    ("dataJson", JsValue::from_str(&loaded.data_json)),
                    ("meta", meta_value(loaded.meta)?),
                ]),
                Err(error) => error_value(error),
            }
        }
        "saveSlot.delete" => {
            let Some(slot) = a.as_string() else {
                return error_value(SlotError::new("invalidSlot", "Save slot name must be a string"));
            };
            match super::web::delete(&slot) {
                Ok(deleted) => object([("ok", JsValue::TRUE), ("deleted", JsValue::from_bool(deleted))]),
                Err(error) => error_value(error),
            }
        }
        _ => Err(type_error("unknown save slot operation")),
    }
}
