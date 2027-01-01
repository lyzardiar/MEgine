//! Shared native/web host dispatch helpers for scene routing, joint validation, and terrain checks.

#[cfg(not(target_arch = "wasm32"))]
use super::Invocation;
#[cfg(not(target_arch = "wasm32"))]
use crate::physics_3d::RaycastScope;
#[cfg(not(target_arch = "wasm32"))]
use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use std::cell::RefCell;

pub(super) fn is_runtime_action_write(op: &str) -> bool {
    matches!(
        op,
        "moveCharacter3D"
            | "enableRagdoll"
            | "disableRagdoll"
            | "applyRagdollImpulse"
            | "replayAnimation"
            | "replayAnimationTracked"
            | "playTimeline"
            | "stopTimeline"
            | "setTimelineTime"
            | "requestReflectionProbeRender"
            | "snapCameraFollow"
            | "consumeCanvasInput"
            | "clearMaterialPropertyBlock"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn joint_body_eligible(
    scope: &RaycastScope,
    current: &RefCell<Option<Invocation>>,
    owner: Option<Entity>,
    body: Entity,
    snapshot: &super::Snapshot,
) -> Option<u64> {
    let id = snapshot.entities.get(&body)?.stable_id?;
    let eligible = scope
        .read(|world, adapter| {
            adapter.is_runtime_scene_entity(world, body)
                && owner.is_none_or(|o| {
                    adapter.runtime_scene_owner(world, Some(o))
                        == adapter.runtime_scene_owner(world, Some(body))
                })
                && current.borrow().as_ref().is_some_and(|inv| {
                    !super::runtime_entities::pending_destruction(world, &inv.ops, body)
                })
        })
        .unwrap_or(false);
    eligible.then_some(id)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn scene_api<'js>(
    ctx: &rquickjs::Ctx<'js>,
    current: &RefCell<Option<Invocation>>,
    op: &str,
    value: rquickjs::Value<'js>,
    session_value: Option<rquickjs::Value<'js>>,
    snapshot: &super::Snapshot,
) -> rquickjs::Result<rquickjs::Value<'js>> {
    use crate::SceneSwitchTarget;
    use rquickjs::{Exception, FromJs, IntoJs, Object, Value, object::Property};

    let or_null = |v: Option<&str>| {
        v.map_or_else(|| Ok(Value::new_null(ctx.clone())), |s| s.into_js(ctx))
    };
    match op {
        "scene.platform" => std::env::consts::OS.into_js(ctx),
        "scene.storageKeys" => current.borrow().as_ref().unwrap().local_keys().into_js(ctx),
        "scene.storageClear" => current.borrow_mut().as_mut().unwrap().clear_local_values().into_js(ctx),
        "scene.getSessionValue" | "scene.storageGet" => {
            let key = value.as_string().and_then(|key| key.to_string().ok());
            let active = current.borrow();
            or_null(key.as_deref().and_then(|key| {
                let invocation = active.as_ref()?;
                if op == "scene.storageGet" { invocation.local_value(key) } else { invocation.scene_value(key) }
            }))
        }
        "scene.setSessionValue" | "scene.storageSet" => {
            let Some(key) = value.as_string().and_then(|key| key.to_string().ok()) else { return false.into_js(ctx); };
            let Some(value) = session_value else { return false.into_js(ctx); };
            let text = value.as_string().and_then(|text| text.to_string().ok());
            if !value.is_null() && text.is_none() { return false.into_js(ctx); }
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().unwrap();
            if op == "scene.storageSet" {
                invocation.set_local_value(&key, text.as_deref()).into_js(ctx)
            } else {
                invocation.set_scene_value(&key, text.as_deref()).into_js(ctx)
            }
        }
        "scene.current" | "scene.additive" => {
            let scene = if op == "scene.current" { &snapshot.scene } else { &snapshot.additive_scene };
            let Some(scene) = scene else { return Ok(Value::new_null(ctx.clone())); };
            let object = Object::new(ctx.clone())?;
            object.prop("name", Property::from(scene.name.as_str()).enumerable())?;
            object.prop("path", Property::from(scene.path.as_str()).enumerable())?;
            object.prop(
                "buildIndex",
                Property::from(
                    scene.build_index.map_or_else(|| Ok(Value::new_null(ctx.clone())), |i| i.into_js(ctx))?,
                )
                .enumerable(),
            )?;
            object.prop("enabledCount", Property::from(scene.enabled_count).enumerable())?;
            Ok(object.into_value())
        }
        "scene.lastError" => {
            let Some((code, message)) = &snapshot.scene_error else { return Ok(Value::new_null(ctx.clone())); };
            let object = Object::new(ctx.clone())?;
            object.prop("code", Property::from(code.as_str()).enumerable())?;
            object.prop("message", Property::from(message.as_str()).enumerable())?;
            Ok(object.into_value())
        }
        "scene.load" | "scene.loadByIndex" | "scene.loadAdditive" | "scene.loadAdditiveByIndex" | "scene.unloadAdditive" => {
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().unwrap();
            invocation
                .request_scene_switch(|| match op {
                    "scene.load" | "scene.loadAdditive" => {
                        SceneSwitchTarget::script_path(String::from_js(ctx, value).ok()?, op == "scene.loadAdditive")
                    }
                    "scene.loadByIndex" | "scene.loadAdditiveByIndex" => {
                        SceneSwitchTarget::script_index(value.as_number()?, op == "scene.loadAdditiveByIndex")
                    }
                    _ => SceneSwitchTarget::script_unload_additive(if value.is_undefined() {
                        None
                    } else {
                        Some(value.as_string()?.to_string().ok()?)
                    }),
                })
                .into_js(ctx)
        }
        _ => Err(Exception::throw_type(ctx, "unknown scene operation")),
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn scene_api_web(
    op: &str,
    value: &wasm_bindgen::JsValue,
    session_value: &wasm_bindgen::JsValue,
    snapshot: &super::Snapshot,
    invocation: &mut super::staging::Invocation,
) -> crate::web_value::JsResult<wasm_bindgen::JsValue> {
    use crate::{SceneSwitchTarget, web_value::*};
    use js_sys::Array;
    use wasm_bindgen::JsValue;

    let or_null_opt = |v: Option<&str>| v.map_or(JsValue::NULL, Into::into);
    match op {
        "scene.platform" => Ok("web".into()),
        "scene.storageKeys" => {
            let keys = Array::new();
            for key in invocation.local_keys() { keys.push(&JsValue::from_str(&key)); }
            Ok(keys.into())
        }
        "scene.storageClear" => Ok(invocation.clear_local_values().into()),
        "scene.storageGet" => Ok(or_null_opt(value.as_string().as_deref().and_then(|key| invocation.local_value(key)))),
        "scene.getSessionValue" => Ok(or_null_opt(value.as_string().as_deref().and_then(|key| invocation.scene_value(key)))),
        "scene.setSessionValue" | "scene.storageSet" => {
            let Some(key) = value.as_string() else { return Ok(false.into()); };
            let text = session_value.as_string();
            if !session_value.is_null() && text.is_none() { return Ok(false.into()); }
            if op == "scene.storageSet" {
                Ok(invocation.set_local_value(&key, text.as_deref()).into())
            } else {
                Ok(invocation.set_scene_value(&key, text.as_deref()).into())
            }
        }
        "scene.current" | "scene.additive" => {
            let scene = if op == "scene.current" { &snapshot.scene } else { &snapshot.additive_scene };
            scene.as_ref().map_or(Ok(JsValue::NULL), |scene| {
                object([
                    ("name", scene.name.as_str().into()),
                    ("path", scene.path.as_str().into()),
                    ("buildIndex", scene.build_index.map_or(JsValue::NULL, Into::into)),
                    ("enabledCount", scene.enabled_count.into()),
                ])
            })
        }
        "scene.lastError" => snapshot.scene_error.as_ref().map_or(Ok(JsValue::NULL), |(code, message)| {
            object([("code", code.as_str().into()), ("message", message.as_str().into())])
        }),
        "scene.load" | "scene.loadByIndex" | "scene.loadAdditive" | "scene.loadAdditiveByIndex" | "scene.unloadAdditive" => {
            Ok(invocation
                .request_scene_switch(|| match op {
                    "scene.load" | "scene.loadAdditive" => {
                        SceneSwitchTarget::script_path(value.as_string()?, op == "scene.loadAdditive")
                    }
                    "scene.loadByIndex" | "scene.loadAdditiveByIndex" => {
                        SceneSwitchTarget::script_index(value.as_f64()?, op == "scene.loadAdditiveByIndex")
                    }
                    _ => value.is_undefined().then_some(SceneSwitchTarget::UnloadAdditive),
                })
                .into())
        }
        _ => Err(type_error("unknown scene operation")),
    }
}
