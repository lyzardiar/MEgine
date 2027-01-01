//! Decode browser values into the same staged operations as QuickJS.

mod actions;
mod components;
mod extended;
#[cfg(test)]
mod audio_mixer_tests;
#[cfg(test)]
mod physics_3d_tests;

use super::{HostBridge, LOGS_PER_FRAME, MAX_TEXT_BYTES, staging::{EntitySnapshot, Snapshot, StagedOp}, truncate_utf8};
use crate::{CanvasGroupWrite, ScriptLogLevel, web_vm::HostCall};
use crate::web_value::{entity as entity_value, *};
use crate::canvas_coordinates::{CONTAINS_POINT, FLUSH_LAYOUT, GET_SCROLL, LAYOUT_RECT, LOCAL_POINT, RAYCAST_ALL, SET_SCROLL};
use js_sys::Array;
use me_ecs::{Entity, LocalTransform};
use wasm_bindgen::{JsValue, closure::Closure};

fn coordinate_pair(value: &JsValue) -> Option<[f64; 2]> {
    if !Array::is_array(value) || get(value, "length").ok()?.as_f64()? != 2.0 { return None; }
    Some([get(value, "0").ok()?.as_f64()?, get(value, "1").ok()?.as_f64()?])
}

pub(crate) fn bridge(host: &HostBridge) -> Closure<HostCall> {
    let current = host.current.clone();
    let async_loads = host.async_loads.clone();
    let timer_callbacks = std::rc::Rc::downgrade(&host.timer_callbacks);
    let raycast_scope = host.raycast_scope.clone();
    Closure::wrap_aborting(Box::new(move |token: u32, op: String, target: JsValue, value: JsValue, notify: JsValue| {
        if crate::asset_reads::handles(&op) {
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token);
            return crate::asset_reads::web(invocation, &op, target, value);
        }
        if crate::async_load::bridge::handles(&op) {
            let owner = {
                let active = current.borrow();
                let Some(invocation) = active.as_ref().filter(|invocation| token == 0 || invocation.token == token) else {
                    return Err(type_error("script host API requires an active callback"));
                };
                invocation.mail_slot
            };
            return crate::async_load::bridge::web(&async_loads, &raycast_scope, owner, &op, [target, value, notify]);
        }
        if crate::local_storage::slots::bridge::handles(&op) {
            if current.borrow().as_ref().filter(|invocation| token == 0 || invocation.token == token).is_none() {
                return Err(type_error("script host API requires an active callback"));
            }
            return crate::local_storage::slots::bridge::web(&raycast_scope, &op, target, value);
        }
        if super::mail::handles(&op) {
            return super::mail::web(&current, &raycast_scope, &timer_callbacks, token, &op, [target, value, notify]);
        }
        if let Some(local) = super::point_velocity_space(&op) {
            let active = current.borrow().as_ref().filter(|invocation| token == 0 || invocation.token == token).map(|invocation| invocation.entity);
            let result = (|| {
                let entity = parse_entity(&target, active?).ok()??;
                let point = vector(&value).ok()?;
                super::point_velocity(&raycast_scope, entity, point, local)
            })();
            return Ok(or_null(result.map(array)));
        }
        if op == FLUSH_LAYOUT {
            let flush = || super::staging::flush_canvas_layout(&current, token, &raycast_scope, true).map(JsValue::from)
                .ok_or_else(|| type_error("script host API requires an active callback"));
            #[cfg(feature = "canvas-layout-replay")]
            {
                use wasm_bindgen::JsCast;
                let global = js_sys::global();
                if let Ok(probe) = get(global.as_ref(), crate::canvas_layout_replay::PROBE_GLOBAL)?.dyn_into::<js_sys::Function>() {
                    return crate::canvas_layout_replay::with_probe(|| probe.call0(&JsValue::UNDEFINED).map(|_| ()), flush);
                }
            }
            return flush();
        }
        if matches!(op.as_str(), "getParticleState2D" | "emitParticles2D" | "playParticles3D" | "stopParticles3D") {
            use super::particle_emit::{entity_reference, playback_command, read_state, stage_emit, stage_playback, unsigned_integer};
            let bad_target = || type_error("expected an entity reference");
            if !target.is_object() { return Err(bad_target()); }
            let entity = entity_reference(get(&target, "lo")?.as_f64(), get(&target, "hi")?.as_f64()).ok_or_else(bad_target)?;
            if op == "getParticleState2D" {
                let Some(state) = read_state(&raycast_scope, entity) else { return Ok(JsValue::NULL); };
                return object([("particleCount", (state.particle_count as f64).into()), ("isPlaying", state.is_playing.into()), ("isPaused", state.is_paused.into())]);
            }
            if let Some(command) = playback_command(&op) {
                let mut active = current.borrow_mut();
                let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token);
                return Ok(JsValue::from_str(stage_playback(&raycast_scope, invocation, entity, command)));
            }
            let count = value.as_f64().ok_or_else(|| type_error("particle count must be a number"))?;
            let count = unsigned_integer(count).ok_or_else(|| range_error("particle count must be an integer from 0 to 4294967295"))?;
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token);
            return Ok(JsValue::from_str(stage_emit(&raycast_scope, invocation, entity, count)));
        }
        if let Some(action) = op.strip_prefix("input.") {
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token)
                .ok_or_else(|| type_error("script host API requires an active callback"))?;
            return actions::dispatch(invocation, action, &target);
        }
        let (entity, snapshot) = {
            let active = current.borrow();
            let Some(invocation) = active.as_ref().filter(|invocation| token == 0 || invocation.token == token) else {
                if op == "getBodyMassProperties2D" { return Ok(JsValue::NULL); }
                return Err(type_error("script host API requires an active callback"));
            };
            (invocation.entity, invocation.snapshot.clone())
        };
        if matches!(op.as_str(), "androidPermissions.getStatus" | "androidPermissions.request") {
            if !target.is_string() { return Err(type_error("Android permission name must be a string")); }
            return Ok(if op == "androidPermissions.getStatus" { JsValue::from_str("unsupported") } else { false.into() });
        }
        if matches!(op.as_str(), "framePacing.getTargetFrameRate" | "framePacing.getVSync") { return Ok(JsValue::NULL); }
        if matches!(op.as_str(), "framePacing.setTargetFrameRate" | "framePacing.setVSync") { return Ok(false.into()); }
        if let Some(op) = op.strip_prefix("quality.") {
            return match op {
                "getLevel" | "getLevelName" => Ok(JsValue::NULL),
                "getLevelCount" => Ok(JsValue::from_f64(0.0)),
                "getLevelNames" => Ok(js_sys::Array::new().into()),
                "setLevel" => {
                    if target.as_f64().is_none() && !target.is_string() {
                        return Err(type_error("quality.setLevel expects a preset index number or name string"));
                    }
                    Ok(false.into())
                }
                _ => Ok(false.into()),
            };
        }
        if op == "getTimeScale" {
            return Ok(super::time::get_scale(current.borrow().as_ref().unwrap(), &raycast_scope).into());
        }
        if op == "setTimeScale" {
            return Ok(super::time::set_scale(current.borrow_mut().as_mut().unwrap(), target.as_f64()).into());
        }
        if super::runtime_entities::handles(&op) && super::runtime_entities::is_write(&op) {
            return object([("ok", false.into()), ("reason", JsValue::from_str("UnsupportedHost"))]);
        }
        if op == "hasComponent" {
            let Some(kind) = value.as_string().and_then(|name| crate::ScriptRuntimeComponent::parse(&name)) else {
                return Err(range_error("UnsupportedComponent"));
            };
            if target.is_object() {
                let owner = get(&target, "__meWorld")?;
                if !owner.is_undefined() && !owner.as_string().is_some_and(|tag| snapshot.matches_world(&tag)) {
                    return Ok(false.into());
                }
            }
            let entity = parse_entity(&target, entity).ok().flatten();
            return Ok(entity.is_some_and(|e| raycast_scope.read(|w, a| a.is_runtime_scene_entity(w, e) && a.supports_runtime_component(kind) && a.has_runtime_component(w, e, kind)).unwrap_or(false)).into());
        }
        if op == "findEntitiesWithTag" { return Ok(js_sys::Array::new().into()); }
        if super::runtime_entities::handles(&op) { return Ok(JsValue::NULL); }
        if op == "audio.playOneShot2D" {
            let source = (|| {
                if target.is_object() {
                    let world = get(&target, "__meWorld").ok()?;
                    if !world.is_undefined() && world.as_string()?.parse::<usize>().ok()? != crate::physics_3d::SCRIPT_ENTITY_WORLD.get()? { return None; }
                }
                parse_entity(&target, entity).ok().flatten()
            })();
            let gain = if value.is_undefined() { Some(1.0) } else { value.as_f64() };
            let (Some(source), Some(gain)) = (source, gain.filter(|gain| (0.0..=1.0).contains(gain))) else { return Ok(false.into()); };
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().expect("active script invocation");
            if raycast_scope.read(|world, adapter| adapter.can_stage_web_one_shot_2d(world, source, invocation.staged_web_one_shots)) != Some(true) {
                return Ok(false.into());
            }
            invocation.staged_web_one_shots += 1;
            invocation.ops.push(StagedOp::WebOneShot2D(source, gain as f32));
            return Ok(true.into());
        }
        if let Some(op) = op.strip_prefix("audio.") {
            return super::audio_mixer::dispatch_web(&current, &raycast_scope, entity, op, [&target, &value, &notify]);
        }
        if matches!(op.as_str(), "allowOneWayPassThrough" | "clearOneWayPassThrough") {
            let actor = parse_entity(&target, None).ok().flatten();
            let platform = if value.is_null() { Some(None) } else { parse_entity(&value, None).ok().flatten().map(Some) };
            let allow = op == "allowOneWayPassThrough";
            let accepted = super::physics2d::stage(current.borrow_mut().as_mut().unwrap(), allow, actor, platform, notify.as_f64());
            return Ok(if allow { accepted.into() } else { JsValue::UNDEFINED });
        }
        if op == "getGravity2D" {
            return Ok(or_null(raycast_scope.read(|world, adapter| adapter.get_gravity_2d(world)).flatten().map(array)));
        }
        if op == "getGravity3D" {
            return Ok(or_null(raycast_scope.read(|world, adapter| adapter.get_gravity_3d(world)).flatten().map(array)));
        }
        if op == "getBodyVelocity3D" {
            let target = if crate::physics_3d::web::entity_world_matches(&target)? { parse_entity(&target, entity).ok().flatten() } else { None };
            let target = target.filter(|e| snapshot.entities.contains_key(e));
            return Ok(or_null(target.and_then(|e| raycast_scope.read(|world, adapter| adapter.get_body_velocity_3d(world, e)).flatten()).map(array)));
        }
        if matches!(op.as_str(), "sampleTerrainHeight" | "sampleTerrainNormal") {
            let (Some(wx), Some(wz)) = (
                value.as_f64().filter(|v| v.is_finite()),
                notify.as_f64().filter(|v| v.is_finite()),
            ) else {
                return Ok(JsValue::NULL);
            };
            let target = if target.is_null() {
                entity
            } else {
                if target.is_object() {
                    let owner = get(&target, "__meWorld")?;
                    if !owner.is_undefined() && !owner.as_string().is_some_and(|tag| snapshot.matches_world(&tag)) {
                        return Ok(JsValue::NULL);
                    }
                }
                parse_entity(&target, entity).ok().flatten()
            };
            let Some(target) = target else {
                return Ok(JsValue::NULL);
            };
            return if op == "sampleTerrainHeight" {
                Ok(raycast_scope.read(|world, adapter| adapter.sample_terrain_height(world, target, wx as f32, wz as f32)).flatten().map_or(JsValue::NULL, JsValue::from))
            } else {
                match raycast_scope.read(|world, adapter| adapter.sample_terrain_normal(world, target, wx as f32, wz as f32)).flatten() {
                    Some([x, y, z]) => object([("x", x.into()), ("y", y.into()), ("z", z.into())]),
                    None => Ok(JsValue::NULL),
                }
            };
        }
        if op == "getBodyMassProperties2D" {
            let properties = parse_entity(&target, entity).ok().flatten().and_then(|entity| snapshot.entities.get(&entity)?.body_mass_properties);
            return properties.map_or(Ok(JsValue::NULL), |properties| object([
                ("mass", properties.mass.into()), ("localCenterOfMass", array(properties.local_center_of_mass)),
                ("worldCenterOfMass", array(properties.world_center_of_mass)), ("inertia", properties.inertia.into()),
            ]));
        }
        if op == RAYCAST_ALL {
            let hits = Array::new();
            for hit in snapshot.canvas_raycast_all(coordinate_pair(&target)) {
                hits.push(&object([("entity", entity_value(hit.entity)), ("canvas", entity_value(hit.canvas)), ("interactable", hit.interactable.into())])?);
            }
            return Ok(hits.into());
        }
        if matches!(op.as_str(), "raycast2D" | "boxCast2D" | "capsuleCast2D" | "overlapPoint2D" | "overlapCapsule2D") {
            return crate::physics_2d::web::dispatch(&raycast_scope, &op, &target, entity);
        }
        if op == "raycast3D" { return raycast_scope.dispatch_web(&target, entity); }
        if matches!(op.as_str(), "shapeCast3D" | "overlapShape3D") {
            return raycast_scope.dispatch_shape_web(&target, entity, op == "shapeCast3D");
        }
        if op == "hasCharacterController3D" {
            return Ok(parse_entity(&target, entity)?.is_some_and(|entity| snapshot.entities.contains_key(&entity) && raycast_scope.has_character_controller(entity)).into());
        }
        if op == "hasNativeComponent" {
            let Some(component) = value.as_string().and_then(|kind| crate::ScriptComponentType::parse(&kind)) else { return Ok(false.into()); };
            if !target.is_object() { return Ok(false.into()); }
            let owner = get(&target, "__meWorld")?;
            if !owner.is_undefined() && !owner.as_string().is_some_and(|tag| snapshot.matches_world(&tag)) { return Ok(false.into()); }
            let entity = parse_entity(&target, None).ok().flatten();
            return Ok(entity.is_some_and(|entity| snapshot.has_native_component(&raycast_scope, entity, component)).into());
        }
        if op == "getCharacterMovement3D" {
            return parse_entity(&target, entity)?.filter(|entity| snapshot.entities.contains_key(entity))
                .and_then(|entity| raycast_scope.character_movement(entity)).map_or(Ok(JsValue::NULL), |movement| movement.to_web());
        }
        if op == "getContacts2D" {
            return crate::contacts_2d::web(&raycast_scope, &target, &value, &notify);
        }
        if op == "getColliderRef2D" {
            let lo = number(&target)? as u32;
            let hi = number(&value)? as u32;
            let entity = Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32)).ok_or_else(|| type_error("expected an EntityId"))?;
            let id = raycast_scope.read(|world, adapter| adapter.get_collider_ref_2d(world, entity)).flatten();
            return Ok(id.map_or(JsValue::NULL, JsValue::from));
        }
        if op == "ignoreCollision2D" {
            let [a, b] = [string(&target)?, string(&value)?];
            let ignore = boolean(&notify)?;
            return Ok(raycast_scope.read(|world, adapter| adapter.ignore_collision_2d(world, &a, &b, ignore)).unwrap_or(false).into());
        }
        if matches!(op.as_str(), GET_SCROLL | SET_SCROLL) {
            let target = (|| {
                let world = crate::physics_3d::SCRIPT_ENTITY_WORLD.get()?;
                if get(&target, "__meWorld").ok()?.as_string()?.parse::<usize>().ok()? != world { return None; }
                parse_entity(&target, None).ok().flatten()
            })();
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().expect("active script invocation");
            if op == SET_SCROLL {
                let position = value.as_f64().zip(notify.as_f64()).map(|(x, y)| [x, y]);
                return Ok(invocation.stage_scroll_rect(&raycast_scope, target, position).into());
            }
            return Ok(invocation.scroll_rect(&raycast_scope, target).map_or(JsValue::NULL, |(_, [x, y])| Array::of2(&x.into(), &y.into()).into()));
        }
        if matches!(op.as_str(), LOCAL_POINT | CONTAINS_POINT | LAYOUT_RECT) {
            let target = parse_entity(&target, None).ok().flatten();
            if op == LAYOUT_RECT {
                let geometry = current.borrow().as_ref().and_then(|invocation| invocation.canvas_geometry(target));
                let Some(rect) = geometry.and_then(|(entity, geometry)| geometry.rect(entity)) else { return Ok(JsValue::NULL); };
                return object([("local", array(rect.local)), ("parent", array(rect.parent))]);
            }
            let point = coordinate_pair(&value);
            let geometry = current.borrow().as_ref().and_then(|invocation| invocation.canvas_geometry(target));
            let result = super::staging::canvas_point(geometry, point);
            return Ok(if op == CONTAINS_POINT { result.is_some_and(|(_, contains)| contains).into() }
                else { result.map_or(JsValue::NULL, |(point, _)| array(point)) });
        }
        if crate::navigation_api::handles(&op) {
            return crate::navigation_api::web::dispatch(&current, &snapshot, entity, &op, [&target, &value, &notify]);
        }
        if crate::wave12_api::handles(&op) {
            return crate::wave12_api::web::dispatch(&op);
        }
        if crate::wave13_api::handles(&op) {
            return crate::wave13_api::web::dispatch(&op);
        }
        if matches!(op.as_str(), "getSiblingIndex" | "setSiblingIndex") {
            let target = parse_entity(&target, None).ok().flatten();
            let position = target.and_then(|target| snapshot.sibling_position(target));
            if op == "getSiblingIndex" { return Ok(position.map_or(JsValue::NULL, |position| position.index.into())); }
            let write = target.zip(position).zip(value.as_f64())
                .and_then(|((target, position), index)| crate::canvas_sibling_order::MoveSibling::new(target, position, index));
            let Some(write) = write else { return Ok(false.into()); };
            current.borrow_mut().as_mut().unwrap().ops.push(StagedOp::MoveSibling(write));
            return Ok(true.into());
        }
        let level = match op.as_str() {
            "info" => Some(ScriptLogLevel::Info), "warn" => Some(ScriptLogLevel::Warn), "error" => Some(ScriptLogLevel::Error), _ => None,
        };
        if let Some(level) = level {
            let message = truncate_utf8(string(&target)?, MAX_TEXT_BYTES);
            let mut active = current.borrow_mut();
            let logs = &mut active.as_mut().expect("active script invocation").logs;
            if logs.len() <= LOGS_PER_FRAME { logs.push((level, message)); }
            return Ok(JsValue::UNDEFINED);
        }
        if op.starts_with("scene.") {
            let mut active = current.borrow_mut();
            return scene_api(&op, &target, &value, &snapshot, active.as_mut().expect("active script invocation"));
        }
        if op == "getRenderTextureSize" {
            let sizes = &snapshot.render_texture_sizes;
            let size = if target.is_undefined() { entity.and_then(|entity| sizes.entities.get(&entity).copied()) }
                else { sizes.get(&crate::render_texture::web_identifier(&target)?) };
            return Ok(size.map_or(JsValue::NULL, |size| array(size.map(|side| side as f32))));
        }
        if op == "resizeRenderTexture" {
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().expect("active script invocation");
            let parsed = (|| {
                let invalid_size = || range_error("InvalidRenderTextureSize");
                let width = crate::render_texture::dimension(value.as_f64()).ok_or_else(invalid_size)?;
                let height = crate::render_texture::dimension(notify.as_f64()).ok_or_else(invalid_size)?;
                Ok::<_, JsValue>(StagedOp::ResizeRenderTexture(crate::render_texture::web_identifier(&target)?, [width, height]))
            })();
            let staged = parsed.inspect_err(|_| { invocation.invalid.get_or_insert_with(|| "invalid host write in resizeRenderTexture".into()); })?;
            invocation.ops.push(staged);
            return Ok(JsValue::UNDEFINED);
        }
        if op == "getInput" { return crate::vm_runtime::input_value(&snapshot.input); }
        if op == "findEntityByName" {
            return Ok(optional_entity(snapshot.find_entity_by_name(&string(&target)?)));
        }
        if op == "getNodeInfo" {
            let Some(info) = parse_entity(&target, entity).ok().flatten().and_then(|target| snapshot.node_info(target)) else {
                return Ok(JsValue::NULL);
            };
            let children = info.children.iter().copied().map(entity_value).collect::<Array>();
            let animation = info.animation.map(|run| object([
                ("run", run.run.to_string().into()), ("finished", run.finished.into()),
            ])).transpose()?;
            return object([
                ("name", info.name.into()), ("parent", optional_entity(info.parent)), ("children", children.into()),
                ("active", info.active.into()), ("hasText", info.has_text.into()), ("hasImage", info.has_image.into()),
                ("imageColor", or_null(info.image_color.map(array))),
                ("textColor", or_null(info.text_color.map(array))),
                ("animation", or_null(animation)),
            ]);
        }
        let body_motion = crate::runtime_api::is_body_motion_write(&op);
        let writing = op.starts_with("set") || body_motion || matches!(op.as_str(), "moveCharacter3D" | "enableRagdoll" | "disableRagdoll" | "applyRagdollImpulse" | "replayAnimation" | "replayAnimationTracked" | "playTimeline" | "stopTimeline" | "setTimelineTime" | "requestReflectionProbeRender" | "snapCameraFollow" | "consumeCanvasInput");
        let scoped = crate::drag_drop::is_write(&op) || matches!(op.as_str(), "getDragSource" | "getDropZone") || op.contains("CanvasGroup") || op.contains("ImageFill") || op.contains("CameraFollow") || matches!(op.as_str(), "setSliderValue" | "setToggleOn" | "setDropdownValue" | "setDropdownOptions");
        let parsed = if scoped && token == 0 && target.is_undefined() {
            Err(type_error("ME API requires an explicit entity target"))
        } else if op.contains("CameraFollow") && target.is_null() {
            Err(type_error("expected a camera entity reference"))
        } else {
            match parse_entity(&target, entity) {
                Err(_) if scoped && !writing => Ok(None),
                result => result,
            }
        };
        if !writing {
            let target = parsed?;
            if op == "isActive" { return Ok(target.is_some_and(|target| snapshot.is_active(target)).into()); }
            return read(&op, target.and_then(|entity| snapshot.entities.get(&entity)));
        }
        let run = (op == "replayAnimationTracked").then(crate::runtime_api::next_animation_run);
        let result = if let Some(run) = run {
            parsed.map(|target| target.filter(|e| snapshot.entities.contains_key(e))
                .map(|e| StagedOp::Runtime(e, crate::ScriptRuntimeCommand::ReplayAnimationTracked(run))))
        } else if matches!(op.as_str(), "setGravity2D" | "setGravity3D") {
            components::runtime(&op, &value).map(|command| Some(StagedOp::Runtime(Entity::PLACEHOLDER, command)))
        } else if body_motion {
            crate::physics_3d::web::entity_world_matches(&target).and_then(|matches| {
                if !matches { return Err(type_error("entity belongs to another world")); }
                let target = parsed?.filter(|e| snapshot.entities.contains_key(e));
                let command = components::runtime(&op, &value)?;
                Ok(target.map(|e| StagedOp::Runtime(e, command)))
            })
        } else { parsed.and_then(|target| write(&op, target, &value, &notify, &snapshot)) };
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().expect("active script invocation");
        match result {
            Ok(Some(write)) => invocation.ops.push(write),
            Ok(None) => {}
            Err(error) => {
                invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}"));
                return Err(error);
            }
        }
        Ok(run.map_or(JsValue::UNDEFINED, |run| run.to_string().into()))
    }) as Box<HostCall>)
}

fn scene_api(op: &str, value: &JsValue, session_value: &JsValue, snapshot: &Snapshot, invocation: &mut super::staging::Invocation) -> JsResult<JsValue> {
    use crate::SceneSwitchTarget;
    match op {
        "scene.platform" => Ok("web".into()),
        "scene.storageKeys" => {
            let keys = Array::new();
            for key in invocation.local_keys() { keys.push(&JsValue::from_str(&key)); }
            Ok(keys.into())
        }
        "scene.storageClear" => Ok(invocation.clear_local_values().into()),
        "scene.storageGet" => Ok(or_null(value.as_string().as_deref().and_then(|key| invocation.local_value(key)))),
        "scene.getSessionValue" => Ok(or_null(value.as_string().as_deref().and_then(|key| invocation.scene_value(key)))),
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
            scene.as_ref().map_or(Ok(JsValue::NULL), |scene| object([
                ("name", scene.name.as_str().into()),
                ("path", scene.path.as_str().into()),
                ("buildIndex", or_null(scene.build_index)),
                ("enabledCount", scene.enabled_count.into()),
            ]))
        }
        "scene.lastError" => snapshot.scene_error.as_ref().map_or(Ok(JsValue::NULL), |(code, message)| object([
            ("code", code.as_str().into()), ("message", message.as_str().into()),
        ])),
        "scene.load" | "scene.loadByIndex" | "scene.loadAdditive" | "scene.loadAdditiveByIndex" | "scene.unloadAdditive" =>
            Ok(invocation.request_scene_switch(|| match op {
                "scene.load" | "scene.loadAdditive" => SceneSwitchTarget::script_path(value.as_string()?, op == "scene.loadAdditive"),
                "scene.loadByIndex" | "scene.loadAdditiveByIndex" => SceneSwitchTarget::script_index(value.as_f64()?, op == "scene.loadAdditiveByIndex"),
                _ => value.is_undefined().then_some(SceneSwitchTarget::UnloadAdditive),
            }).into()),
        _ => Err(type_error("unknown scene operation")),
    }
}

fn read(op: &str, state: Option<&EntitySnapshot>) -> JsResult<JsValue> {
    Ok(match op {
        "getAnchoredPosition" => or_null(state.and_then(|entry| entry.anchored_position).map(array)),
        "getFixedRect" => or_null(state.and_then(|entry| entry.fixed_rect).map(|rect| array(rect.components()))),
        "getRectRotation" => or_null(state.and_then(|entry| entry.rect_rotation)),
        "getTransform" => match state.and_then(|entry| entry.transform) {
            Some(transform) => {
                let position = array(transform.translation);
                object([("position", position.clone()), ("translation", position), ("rotation", array(transform.rotation)), ("scale", array(transform.scale))])?
            }
            None => JsValue::NULL,
        },
        "getText" => or_null(state.and_then(|entry| entry.text.as_deref())),
        "getButtonInteractable" => or_null(state.and_then(|entry| entry.button_interactable)),
        "getMeshRendererEnabled" => or_null(state.and_then(|entry| entry.mesh_renderer_enabled)),
        "getImageColor" => or_null(state.and_then(|entry| entry.image_color).map(array)),
        "getSpriteOrder" => or_null(state.and_then(|entry| entry.sprite_order)),
        "getSpriteColor" => or_null(state.and_then(|entry| entry.sprite_color).map(array)),
        "getSliderValue" => or_null(state.and_then(|entry| entry.slider_value)),
        "getToggleOn" => or_null(state.and_then(|entry| entry.toggle_on)),
        "getDropdownValue" => or_null(state.and_then(|entry| entry.dropdown_value)),
        "getBodyVelocity2D" => or_null(state.and_then(|entry| entry.body_motion).map(|motion| array(motion.velocity))),
        "getFixedJoint2D" => state.and_then(|entry| entry.fixed_joint.as_deref()).map_or(Ok(JsValue::NULL), components::joint)?,
        "getHingeJoint2D" => state.and_then(|entry| entry.hinge_joint.as_deref()).map_or(Ok(JsValue::NULL), components::hinge)?,
        "isGrounded2D" => state.and_then(|entry| entry.body_motion).is_some_and(|motion| motion.grounded).into(),
        "getCanvasSize" => or_null(state.and_then(|entry| entry.canvas_size).map(array)),
        "getDragSource" => {
            let Some(source) = state.and_then(|entry| entry.drag_source.as_ref()) else { return Ok(JsValue::NULL); };
            object([("enabled", source.enabled.into()), ("interactable", source.interactable.into()), ("channel", source.channel.as_str().into()),
                ("payloadTag", source.payload_tag.as_str().into()), ("payloadQuantity", source.payload_quantity.into())])?
        }
        "getDropZone" => {
            let Some(zone) = state.and_then(|entry| entry.drop_zone.as_ref()) else { return Ok(JsValue::NULL); };
            let channels: Array = zone.accepted_channels.iter().map(|channel| JsValue::from_str(channel)).collect();
            object([("enabled", zone.enabled.into()), ("interactable", zone.interactable.into()), ("acceptedChannels", channels.into()),
                ("allowSelfDrop", zone.allow_self_drop.into()), ("dropCount", zone.drop_count.into())])?
        }
        "getCanvasGroupAlpha" => or_null(state.and_then(|entry| entry.canvas_group).map(|group| group.alpha)),
        "getCanvasGroupInteractable" => or_null(state.and_then(|entry| entry.canvas_group).map(|group| group.interactable)),
        "getCanvasGroupBlocksRaycasts" => or_null(state.and_then(|entry| entry.canvas_group).map(|group| group.blocks_raycasts)),
        "getCanvasGroupIgnoreParentGroups" => or_null(state.and_then(|entry| entry.canvas_group).map(|group| group.ignore_parent_groups)),
        "getImageFillAmount" => or_null(state.and_then(|entry| entry.image_fill).map(|image| image.fill.amount)),
        "getImageFill" => state.and_then(|entry| entry.image_fill).map_or(Ok(JsValue::NULL), components::image)?,
        _ => match extended::read(op, state) {
            Some(result) => result?,
            None => return Err(type_error("unknown script host operation")),
        },
    })
}

fn write(op: &str, target: Option<Entity>, value: &JsValue, notify: &JsValue, snapshot: &Snapshot) -> JsResult<Option<StagedOp>> {
    use crate::ScriptRuntimeCommand;
    let present = target.filter(|target| snapshot.entities.contains_key(target));
    let stable_id = |target| snapshot.entities.get(&target)?.stable_id;
    let command = match op {
        "moveCharacter3D" => {
            let displacement = crate::physics_3d::character_displacement(value)?;
            present.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::MoveCharacter3D(displacement)))
        }
        "enableRagdoll" | "disableRagdoll" | "applyRagdollImpulse" => {
            let command = components::runtime(op, value)?;
            present.map(|entity| StagedOp::Runtime(entity, command))
        }
        op if crate::drag_drop::is_write(op) => {
            use crate::ScriptCanvasDragWrite::*;
            let (command, source) = match op {
                "setDragSourceInteractable" => (SourceInteractable(boolean(value)?), true),
                "setDragChannel" => (Channel(string(value)?), true),
                "setDragPayload" => {
                    let quantity = number(notify)?;
                    if quantity.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&quantity) {
                        return Err(type_error("payload quantity must be an unsigned 32-bit integer"));
                    }
                    (Payload { tag: string(value)?, quantity: quantity as u32 }, true)
                }
                "setDropZoneInteractable" => (ZoneInteractable(boolean(value)?), false),
                "setDropZoneChannels" => {
                    if !Array::is_array(value) { return Err(type_error("expected an array of channel names")); }
                    let channels = Array::from(value).iter().map(|name| string(&name)).collect::<JsResult<_>>()?;
                    (ZoneChannels(channels), false)
                }
                _ => unreachable!("validated Canvas drag operation"),
            };
            present.filter(|entity| snapshot.entities.get(entity).is_some_and(|entry| {
                if source { entry.drag_source.is_some() } else { entry.drop_zone.is_some() }
            })).map(|entity| StagedOp::CanvasDrag(entity, command))
        }
        "setCanvasGroupAlpha" => present.zip(Some(CanvasGroupWrite::Alpha(number(value)? as f32))).map(|(target, write)| StagedOp::CanvasGroup(target, write)),
        "setCanvasGroupInteractable" | "setCanvasGroupBlocksRaycasts" | "setCanvasGroupIgnoreParentGroups" => {
            let flag = boolean(value)?;
            let command = match op {
                "setCanvasGroupInteractable" => CanvasGroupWrite::Interactable(flag),
                "setCanvasGroupBlocksRaycasts" => CanvasGroupWrite::BlocksRaycasts(flag),
                _ => CanvasGroupWrite::IgnoreParentGroups(flag),
            };
            present.map(|target| StagedOp::CanvasGroup(target, command))
        }
        "setImageFill" | "setImageFillAmount" => {
            let patch = components::image_write(op, value)?;
            present.filter(|entity| snapshot.entities.get(entity).is_some_and(|entry| entry.image_fill.is_some())).map(|target| StagedOp::ImageFill(target, patch))
        }
        "setCameraFollowTarget" | "snapCameraFollow" | "setCameraFollowOffset" | "setCameraFollowBounds" => {
            let command = components::camera(op, target, value, notify, stable_id)?;
            present.zip(command).map(|(target, command)| StagedOp::Runtime(target, ScriptRuntimeCommand::CameraFollow(command)))
        }
        "setSliderValue" | "setToggleOn" | "setDropdownValue" | "setDropdownOptions" => {
            let (command, notify) = components::control(op, value, notify)?;
            present.map(|target| StagedOp::Canvas(target, command, notify))
        }
        _ => {
            let Some(target) = present else { return Ok(None); };
            Some(match op {
                "setPosition" => StagedOp::Position(target, vector(value)?),
                "setAnchoredPosition" => StagedOp::AnchoredPosition(target, vector(value)?),
                "setFixedRect" => {
                    if snapshot.entities.get(&target).and_then(|entry| entry.fixed_rect).is_none() { return Ok(None); }
                    if !Array::is_array(value) || number(&get(value, "length")?)? != 4.0 {
                        return Err(range_error("expected [width, height, pivotX, pivotY]"));
                    }
                    let component = |key| number(&get(value, key)?);
                    let rect = crate::ScriptFixedRect::new([component("0")?, component("1")?, component("2")?, component("3")?])
                        .ok_or_else(|| range_error("fixed RectTransform size or pivot out of range"))?;
                    StagedOp::FixedRect(target, rect)
                }
                "setRectRotation" => {
                    let degrees = number(value)? as f32;
                    if !degrees.is_finite() { return Err(range_error("non-finite RectTransform rotation")); }
                    StagedOp::RectRotation(target, degrees)
                }
                "setTransform" => {
                    let position = get(value, "position")?;
                    let position = if position.is_undefined() { get(value, "translation")? } else { position };
                    StagedOp::Transform(target, LocalTransform {
                        translation: vector(&position)?, rotation: vector(&get(value, "rotation")?)?,
                        scale: vector(&get(value, "scale")?)?, ..LocalTransform::IDENTITY
                    })
                }
                "setText" => {
                    let text = string(value)?;
                    if text.len() > MAX_TEXT_BYTES { return Err(range_error("text exceeds 16 KiB")); }
                    StagedOp::Text(target, text)
                }
                "setSpriteOrder" => StagedOp::SpriteOrder(target, number(value)? as i32),
                "setSpriteColor" => StagedOp::SpriteColor(target, vector(value)?.map(|value| value.clamp(0.0, 1.0))),
                "setActive" => StagedOp::Active(target, boolean(value)?),
                "setFixedJointConnectedBody" => {
                    let binding = if value.is_null() { None } else {
                        if value.is_undefined() { return Err(type_error("expected an entity reference")); }
                        let Some(body) = parse_entity(value, None)? else { return Ok(None); };
                        if body == target { return Err(range_error("self-connected joint")); }
                        let Some(id) = stable_id(body) else { return Ok(None); };
                        Some((body, id))
                    };
                    StagedOp::Runtime(target, ScriptRuntimeCommand::FixedJointConnectedBody(binding))
                }
                _ => StagedOp::Runtime(target, components::runtime(op, value)?),
            })
        }
    };
    Ok(command)
}

fn or_null(value: Option<impl Into<JsValue>>) -> JsValue { value.map_or(JsValue::NULL, Into::into) }
