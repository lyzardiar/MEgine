//! QuickJS and Web host-bridge adapters for `asyncLoad.*` operations.

use super::{AsyncSceneLoadQueue, LoadEventKind, PreloadItemResult, Queue};
use crate::SceneSwitchTarget;
use std::cell::RefCell;

pub(crate) fn handles(op: &str) -> bool {
    matches!(op, "asyncLoad.preload" | "asyncLoad.scene" | "asyncLoad.cancel" | "asyncLoad.activate")
}

pub(crate) fn is_write(op: &str) -> bool {
    matches!(op, "asyncLoad.scene" | "asyncLoad.activate")
}

fn parse_target_str_or_num(path: Option<String>, index: Option<f64>, additive: bool) -> Option<SceneSwitchTarget> {
    if let Some(path) = path {
        return SceneSwitchTarget::script_path(path, additive);
    }
    if let Some(index) = index {
        return SceneSwitchTarget::script_index(index, additive);
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native<'js>(
    ctx: &rquickjs::Ctx<'js>,
    queue: &RefCell<Queue>,
    raycast_scope: &crate::physics_3d::RaycastScope,
    owner: Option<crate::lifecycle::SlotKey>,
    op: &str,
    args: [rquickjs::Value<'js>; 3],
) -> rquickjs::Result<rquickjs::Value<'js>> {
    use rquickjs::{Exception, IntoJs, Persistent, Value};

    let [a, b, c] = args;
    match op {
        "asyncLoad.preload" => {
            let Some(arr) = a.as_array() else {
                return Err(Exception::throw_type(ctx, "Expected an array of asset references"));
            };
            let mut refs = Vec::with_capacity(arr.len());
            for idx in 0..arr.len() {
                let item: Value = arr.get(idx)?;
                let Some(text) = item.as_string().and_then(|s| s.to_string().ok()) else {
                    return Err(Exception::throw_type(ctx, "Asset references must be strings"));
                };
                refs.push(text);
            }
            let callback = b.into_function().ok_or_else(|| Exception::throw_type(ctx, "Expected an async load callback"))?;
            let (sources, project_root) = raycast_scope
                .read(|world, _| {
                    let sources = world.get_resource::<crate::ScriptAssetSources>().cloned();
                    let root = world.get_resource::<AsyncSceneLoadQueue>().and_then(|q| q.project_root().map(std::path::Path::to_path_buf));
                    (sources, root)
                })
                .unwrap_or((None, None));
            let id = queue
                .borrow_mut()
                .start_preload(owner, refs, sources, project_root, Persistent::save(ctx, callback))
                .map_err(|msg| Exception::throw_range(ctx, msg))?;
            (id as f64).into_js(ctx)
        }
        "asyncLoad.scene" => {
            let opts = b.as_object().ok_or_else(|| Exception::throw_type(ctx, "Expected scene load options"))?;
            let additive = opts.get::<_, Value>("additive")?.as_bool().unwrap_or(false);
            let activate_on_ready = opts.get::<_, Value>("activateOnReady")?.as_bool().unwrap_or(true);
            let target = parse_target_str_or_num(
                a.as_string().and_then(|s| s.to_string().ok()),
                a.as_number(),
                additive,
            ).ok_or_else(|| Exception::throw_type(ctx, "Expected a valid scene path, unique name, or build index"))?;
            let callback = c.into_function().ok_or_else(|| Exception::throw_type(ctx, "Expected an async load callback"))?;
            let id = enqueue_via_scope(raycast_scope, target, additive, activate_on_ready)
                .map_err(|msg| Exception::throw_type(ctx, msg))?;
            queue.borrow_mut().register_scene(id, owner, Persistent::save(ctx, callback));
            (id as f64).into_js(ctx)
        }
        "asyncLoad.cancel" => {
            let id = a.as_number().filter(|n| n.is_finite() && *n >= 1.0 && n.fract() == 0.0).map(|n| n as u64)
                .ok_or_else(|| Exception::throw_type(ctx, "Expected a numeric async load request ID"))?;
            let is_scene = b.as_string().and_then(|s| s.to_string().ok()).as_deref() == Some("scene");
            let canceled = cancel_via_scope(queue, raycast_scope, id, is_scene);
            canceled.into_js(ctx)
        }
        "asyncLoad.activate" => {
            let id = a.as_number().filter(|n| n.is_finite() && *n >= 1.0 && n.fract() == 0.0).map(|n| n as u64)
                .ok_or_else(|| Exception::throw_type(ctx, "Expected a numeric async load request ID"))?;
            let is_scene = b.as_string().and_then(|s| s.to_string().ok()).as_deref() == Some("scene");
            let activated = is_scene && activate_via_scope(queue, raycast_scope, id);
            activated.into_js(ctx)
        }
        _ => Err(Exception::throw_type(ctx, "Unknown asyncLoad operation")),
    }
}

fn enqueue_via_scope(
    raycast_scope: &crate::physics_3d::RaycastScope,
    target: SceneSwitchTarget,
    additive: bool,
    activate_on_ready: bool,
) -> Result<u64, &'static str> {
    raycast_scope
        .read(|world, _| {
            let queue = world.get_resource::<AsyncSceneLoadQueue>()?;
            Some(queue.enqueue_shared(target, additive, activate_on_ready))
        })
        .flatten()
        .unwrap_or(Err("Async scene loading is unavailable"))
}

fn cancel_via_scope(queue: &RefCell<Queue>, raycast_scope: &crate::physics_3d::RaycastScope, id: u64, is_scene: bool) -> bool {
    if !is_scene {
        return queue.borrow_mut().cancel_preload(id);
    }
    let scene_ok = raycast_scope
        .read(|world, _| world.get_resource::<AsyncSceneLoadQueue>().map(|q| q.cancel_shared(id)))
        .flatten()
        .unwrap_or(false);
    queue.borrow_mut().cancel_scene(id) || scene_ok
}

fn activate_via_scope(queue: &RefCell<Queue>, raycast_scope: &crate::physics_3d::RaycastScope, id: u64) -> bool {
    if !queue.borrow().has_scene(id) {
        return false;
    }
    raycast_scope
        .read(|world, _| world.get_resource::<AsyncSceneLoadQueue>().is_some_and(|q| q.activate_shared(id)))
        .unwrap_or(false)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn event_to_js<'js>(ctx: &rquickjs::Ctx<'js>, event: &LoadEventKind) -> rquickjs::Result<(&'static str, rquickjs::Object<'js>)> {
    use rquickjs::{Array, Object, Value};

    let items_to_js = |items: &[PreloadItemResult]| -> rquickjs::Result<Array<'js>> {
        let arr = Array::new(ctx.clone())?;
        for (idx, item) in items.iter().enumerate() {
            let obj = Object::new(ctx.clone())?;
            obj.set("reference", item.reference.as_str())?;
            obj.set("ok", item.ok)?;
            match item.path.as_deref() {
                Some(path) => obj.set("path", path)?,
                None => obj.set("path", Value::new_null(ctx.clone()))?,
            }
            obj.set("bytes", item.bytes as f64)?;
            obj.set("fromCache", item.from_cache)?;
            if let Some(code) = item.error_code {
                let err = Object::new(ctx.clone())?;
                err.set("code", code)?;
                err.set("message", item.error_message.as_deref().unwrap_or(""))?;
                obj.set("error", err)?;
            } else {
                obj.set("error", Value::new_null(ctx.clone()))?;
            }
            arr.set(idx, obj)?;
        }
        Ok(arr)
    };

    let obj = Object::new(ctx.clone())?;
    let kind = match event {
        LoadEventKind::Progress { progress, phase, completed, total, failed, current } => {
            obj.set("progress", *progress as f64)?;
            obj.set("phase", *phase)?;
            obj.set("completed", *completed as f64)?;
            obj.set("total", *total as f64)?;
            obj.set("failed", *failed as f64)?;
            match current.as_deref() {
                Some(value) => obj.set("current", value)?,
                None => obj.set("current", Value::new_null(ctx.clone()))?,
            }
            "progress"
        }
        LoadEventKind::PreloadDone { items, failed, total } => {
            obj.set("ok", *failed == 0)?;
            obj.set("progress", 1.0)?;
            obj.set("total", *total as f64)?;
            obj.set("loaded", (*total - *failed) as f64)?;
            obj.set("failed", *failed as f64)?;
            obj.set("items", items_to_js(items)?)?;
            "preloadDone"
        }
        LoadEventKind::SceneDone { scene } => {
            obj.set("name", scene.name.as_str())?;
            obj.set("path", scene.path.as_str())?;
            match scene.build_index {
                Some(index) => obj.set("buildIndex", index as f64)?,
                None => obj.set("buildIndex", Value::new_null(ctx.clone()))?,
            }
            obj.set("enabledCount", scene.enabled_count as f64)?;
            "sceneDone"
        }
        LoadEventKind::Failed { code, message, items, failed, total } => {
            obj.set("code", code.as_str())?;
            obj.set("message", message.as_str())?;
            obj.set("failed", *failed as f64)?;
            obj.set("total", *total as f64)?;
            if let Some(items) = items {
                obj.set("items", items_to_js(items)?)?;
            }
            "error"
        }
        LoadEventKind::Canceled => {
            obj.set("code", "canceled")?;
            obj.set("message", "Async load request was canceled")?;
            "canceled"
        }
    };
    Ok((kind, obj))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web(
    queue: &RefCell<Queue>,
    raycast_scope: &crate::physics_3d::RaycastScope,
    owner: Option<crate::lifecycle::SlotKey>,
    op: &str,
    args: [wasm_bindgen::JsValue; 3],
) -> crate::web_value::JsResult<wasm_bindgen::JsValue> {
    use crate::web_value::{get, type_error};
    use js_sys::{Array, Function};
    use wasm_bindgen::{JsCast, JsValue};

    let [a, b, c] = args;
    match op {
        "asyncLoad.preload" => {
            if !Array::is_array(&a) {
                return Err(type_error("Expected an array of asset references"));
            }
            let arr = a.unchecked_into::<Array>();
            let mut refs = Vec::with_capacity(arr.length() as usize);
            for idx in 0..arr.length() {
                let Some(text) = arr.get(idx).as_string() else {
                    return Err(type_error("Asset references must be strings"));
                };
                refs.push(text);
            }
            let callback = b.dyn_into::<Function>().map_err(|_| type_error("Expected an async load callback"))?;
            let sources = raycast_scope.read(|world, _| world.get_resource::<crate::ScriptAssetSources>().cloned()).flatten();
            let id = queue
                .borrow_mut()
                .start_preload(owner, refs, sources, None, callback)
                .map_err(type_error)?;
            Ok(JsValue::from_f64(id as f64))
        }
        "asyncLoad.scene" => {
            let additive = get(&b, "additive").ok().and_then(|v| v.as_bool()).unwrap_or(false);
            let activate_on_ready = get(&b, "activateOnReady").ok().and_then(|v| v.as_bool()).unwrap_or(true);
            let target = parse_target_str_or_num(a.as_string(), a.as_f64(), additive)
                .ok_or_else(|| type_error("Expected a valid scene path, unique name, or build index"))?;
            let callback = c.dyn_into::<Function>().map_err(|_| type_error("Expected an async load callback"))?;
            let id = enqueue_via_scope(raycast_scope, target, additive, activate_on_ready).map_err(type_error)?;
            queue.borrow_mut().register_scene(id, owner, callback);
            Ok(JsValue::from_f64(id as f64))
        }
        "asyncLoad.cancel" => {
            let id = a.as_f64().filter(|n| n.is_finite() && *n >= 1.0 && n.fract() == 0.0).map(|n| n as u64)
                .ok_or_else(|| type_error("Expected a numeric async load request ID"))?;
            let is_scene = b.as_string().as_deref() == Some("scene");
            Ok(JsValue::from_bool(cancel_via_scope(queue, raycast_scope, id, is_scene)))
        }
        "asyncLoad.activate" => {
            let id = a.as_f64().filter(|n| n.is_finite() && *n >= 1.0 && n.fract() == 0.0).map(|n| n as u64)
                .ok_or_else(|| type_error("Expected a numeric async load request ID"))?;
            let is_scene = b.as_string().as_deref() == Some("scene");
            Ok(JsValue::from_bool(is_scene && activate_via_scope(queue, raycast_scope, id)))
        }
        _ => Err(type_error("Unknown asyncLoad operation")),
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn event_to_web(event: &LoadEventKind) -> crate::web_value::JsResult<(&'static str, wasm_bindgen::JsValue)> {
    use crate::web_value::object;
    use js_sys::Array;
    use wasm_bindgen::JsValue;

    let items_to_js = |items: &[PreloadItemResult]| -> crate::web_value::JsResult<JsValue> {
        let arr = Array::new();
        for item in items {
            let err = match item.error_code {
                Some(code) => object([
                    ("code", JsValue::from_str(code)),
                    ("message", JsValue::from_str(item.error_message.as_deref().unwrap_or(""))),
                ])?,
                None => JsValue::NULL,
            };
            let entry = object([
                ("reference", JsValue::from_str(&item.reference)),
                ("ok", JsValue::from_bool(item.ok)),
                ("path", item.path.as_deref().map_or(JsValue::NULL, JsValue::from_str)),
                ("bytes", JsValue::from_f64(item.bytes as f64)),
                ("fromCache", JsValue::from_bool(item.from_cache)),
                ("error", err),
            ])?;
            arr.push(&entry);
        }
        Ok(arr.into())
    };

    Ok(match event {
        LoadEventKind::Progress { progress, phase, completed, total, failed, current } => (
            "progress",
            object([
                ("progress", JsValue::from_f64(*progress as f64)),
                ("phase", JsValue::from_str(phase)),
                ("completed", JsValue::from_f64(*completed as f64)),
                ("total", JsValue::from_f64(*total as f64)),
                ("failed", JsValue::from_f64(*failed as f64)),
                ("current", current.as_deref().map_or(JsValue::NULL, JsValue::from_str)),
            ])?,
        ),
        LoadEventKind::PreloadDone { items, failed, total } => (
            "preloadDone",
            object([
                ("ok", JsValue::from_bool(*failed == 0)),
                ("progress", JsValue::from_f64(1.0)),
                ("total", JsValue::from_f64(*total as f64)),
                ("loaded", JsValue::from_f64((*total - *failed) as f64)),
                ("failed", JsValue::from_f64(*failed as f64)),
                ("items", items_to_js(items)?),
            ])?,
        ),
        LoadEventKind::SceneDone { scene } => (
            "sceneDone",
            object([
                ("name", JsValue::from_str(&scene.name)),
                ("path", JsValue::from_str(&scene.path)),
                ("buildIndex", scene.build_index.map_or(JsValue::NULL, |i| JsValue::from_f64(i as f64))),
                ("enabledCount", JsValue::from_f64(scene.enabled_count as f64)),
            ])?,
        ),
        LoadEventKind::Failed { code, message, items, failed, total } => {
            let mut props: Vec<(&'static str, JsValue)> = vec![
                ("code", JsValue::from_str(code)),
                ("message", JsValue::from_str(message)),
                ("failed", JsValue::from_f64(*failed as f64)),
                ("total", JsValue::from_f64(*total as f64)),
            ];
            if let Some(items) = items {
                props.push(("items", items_to_js(items)?));
            }
            ("error", object(props)?)
        }
        LoadEventKind::Canceled => (
            "canceled",
            object([
                ("code", JsValue::from_str("canceled")),
                ("message", JsValue::from_str("Async load request was canceled")),
            ])?,
        ),
    })
}
