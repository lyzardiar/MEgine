//! Decode typed host requests and append writes to the active invocation.

use super::{Invocation, LOGS_PER_FRAME, MAX_TEXT_BYTES, Snapshot, StagedOp, array, entity_object, truncate_utf8};
use crate::{ScriptLogLevel, camera_follow::CameraFollowApi, canvas_controls::parse_canvas_write, sorting_group::SortingGroupField, canvas_group::GroupField, image_fill::ImageFillApi, physics_3d::unsigned_mask};
use crate::runtime_api::{ScriptRuntimeCommand, is_body_motion_write, parse_runtime_write};
use crate::{joints_2d_host, joints_3d_host};
use crate::canvas_coordinates::{CONTAINS_POINT, LAYOUT_RECT, LOCAL_POINT, RAYCAST_ALL};
use me_ecs::{Entity, LocalTransform};
use rquickjs::{Array, Ctx, Exception, FromJs, IntoJs, Object, Value};
use std::cell::RefCell;

mod localization;
mod drag_drop;
mod android_permissions;
mod frame_pacing;
mod quality;

pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &crate::physics_3d::RaycastScope, token: u32, op: &str, [a, b, notify]: [Option<Value<'js>>; 3]) -> rquickjs::Result<Value<'js>> {
    if let Some(local) = super::point_velocity_space(op) {
        let active = valid_invocation(current.borrow().as_ref(), token).map(|invocation| invocation.entity);
        let result = (|| {
            let target = parse_target(ctx, a.unwrap_or_else(|| Value::new_undefined(ctx.clone())), active?).inspect_err(|_| { ctx.catch(); }).ok()??;
            let point = finite_vector(ctx, b?, "point must be finite").inspect_err(|_| { ctx.catch(); }).ok()?;
            super::point_velocity(scope, target, point, local)
        })();
        return Ok(match result { Some(velocity) => array(ctx, velocity)?.into_value(), None => Value::new_null(ctx.clone()) });
    }
    let (entity, snapshot, reload) = {
        let active = current.borrow();
        let Some(invocation) = valid_invocation(active.as_ref(), token) else {
            if op == "getBodyMassProperties2D" { return Ok(Value::new_null(ctx.clone())); }
            return Err(Exception::throw_type(ctx, "script host API requires an active callback"));
        };
        (invocation.entity, invocation.snapshot.clone(), invocation.reload.clone())
    };
    let overlay = reload.as_ref().and_then(super::reload::ReloadAccess::overlay);
    let a = a.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
    if matches!(op, "androidPermissions.getStatus" | "androidPermissions.request") {
        return android_permissions::dispatch(ctx, current, &snapshot, op, a);
    }
    if let Some(op) = op.strip_prefix("framePacing.") {
        return frame_pacing::dispatch(ctx, current, &snapshot, op, a);
    }
    if let Some(op) = op.strip_prefix("quality.") {
        return quality::dispatch(ctx, current, &snapshot, op, a);
    }
    if op == "getTimeScale" {
        return super::time::get_scale(current.borrow().as_ref().unwrap(), scope).into_js(ctx);
    }
    if op == "setTimeScale" {
        return super::time::set_scale(current.borrow_mut().as_mut().unwrap(), a.as_number()).into_js(ctx);
    }
    if super::runtime_entities::handles(op) {
        return super::runtime_entities::dispatch(ctx, current, scope, op, a, b, entity);
    }
    if matches!(op, "allowOneWayPassThrough" | "clearOneWayPassThrough") {
        let parse = |value: &Value| {
            let object = value.as_object()?;
            let half = |key| object.get::<_, Value>(key).inspect_err(|_| { ctx.catch(); }).ok()?.as_number();
            super::particle_emit::entity_reference(half("lo"), half("hi"))
        };
        let actor = parse(&a);
        let platform = b.as_ref().and_then(|v| if v.is_null() { Some(None) } else { parse(v).map(Some) });
        let allow = op == "allowOneWayPassThrough";
        let accepted = super::physics2d::stage(current.borrow_mut().as_mut().unwrap(), allow, actor, platform, notify.as_ref().and_then(Value::as_number));
        return if allow { accepted.into_js(ctx) } else { Ok(Value::new_undefined(ctx.clone())) };
    }
    if op == "hasNativeComponent" {
        let Some(component) = b.as_ref().and_then(Value::as_string).and_then(|kind| kind.to_string().ok()).and_then(|kind| crate::ScriptComponentType::parse(&kind)) else { return false.into_js(ctx); };
        let Some(target) = a.as_object() else { return false.into_js(ctx); };
        let owner: Value = target.get("__meWorld")?;
        if !owner.is_undefined() && !owner.as_string().and_then(|tag| tag.to_string().ok()).is_some_and(|tag| snapshot.matches_world(&tag)) { return false.into_js(ctx); }
        let entity = canvas_target(ctx, a, None, false, false, "native component")?;
        return entity.is_some_and(|entity| snapshot.has_native_component(scope, entity, component)).into_js(ctx);
    }
    if op == "getGravity2D" {
        return scope.read(|world, adapter| adapter.get_gravity_2d(world)).flatten()
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| array(ctx, value).map(Array::into_value));
    }
    if matches!(op, "getGravity3D" | "getBodyVelocity3D") {
        let value = if op == "getGravity3D" { scope.read(|world, adapter| adapter.get_gravity_3d(world)).flatten() } else {
            let target = if crate::physics_3d::entity_world_matches(&a)? { canvas_target(ctx, a, entity, false, false, "body velocity")? } else { None };
            target.and_then(|target| scope.read(|world, adapter| adapter.get_body_velocity_3d(world, target)).flatten())
        };
        return value.map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| array(ctx, value).map(Array::into_value));
    }
    if op == "getBodyMassProperties2D" {
        let target = match parse_target(ctx, a, entity) {
            Ok(target) => target,
            Err(error) => {
                if error.is_exception() { ctx.catch(); }
                None
            }
        };
        let Some(properties) = target.and_then(|entity| snapshot.entities.get(&entity)?.body_mass_properties) else {
            return Ok(Value::new_null(ctx.clone()));
        };
        let result = Object::new(ctx.clone())?;
        result.set("mass", properties.mass)?;
        result.set("localCenterOfMass", array(ctx, properties.local_center_of_mass)?)?;
        result.set("worldCenterOfMass", array(ctx, properties.world_center_of_mass)?)?;
        result.set("inertia", properties.inertia)?;
        return Ok(result.into_value());
    }
    if op == RAYCAST_ALL {
        let hits = Array::new(ctx.clone())?;
        for (index, hit) in snapshot.canvas_raycast_all(coordinate_pair(ctx, a)).into_iter().enumerate() {
            let value = Object::new(ctx.clone())?;
            value.set("entity", entity_object(ctx, hit.entity)?)?;
            value.set("canvas", entity_object(ctx, hit.canvas)?)?;
            value.set("interactable", hit.interactable)?;
            hits.set(index, value)?;
        }
        return Ok(hits.into_value());
    }
    if matches!(op, "getSiblingIndex" | "setSiblingIndex") {
        let target = match canvas_target(ctx, a, None, false, false, "Canvas sibling order") {
            Ok(target) => target,
            Err(error) => {
                if error.is_exception() { ctx.catch(); }
                None
            }
        };
        let position = target.and_then(|target| snapshot.sibling_position(target));
        if op == "getSiblingIndex" {
            return position.map_or_else(|| Ok(Value::new_null(ctx.clone())), |position| position.index.into_js(ctx));
        }
        let write = target.zip(position).zip(b.as_ref().and_then(Value::as_number))
            .and_then(|((target, position), index)| crate::canvas_sibling_order::MoveSibling::new(target, position, index));
        let Some(write) = write else { return false.into_js(ctx); };
        let staged = StagedOp::MoveSibling(write);
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().unwrap();
        invocation.stage_reload_write(Some(&staged)).map_err(|reason| reject(ctx, invocation, op, reason))?;
        invocation.ops.push(staged);
        return true.into_js(ctx);
    }
    if matches!(op, LOCAL_POINT | CONTAINS_POINT | LAYOUT_RECT) {
        let target = canvas_target(ctx, a, None, false, false, "Canvas").unwrap_or_else(|_| { ctx.catch(); None });
        if op == LAYOUT_RECT {
            let geometry = current.borrow().as_ref().and_then(|invocation| invocation.canvas_geometry(target));
            let Some(rect) = geometry.and_then(|(entity, geometry)| geometry.rect(entity)) else { return Ok(Value::new_null(ctx.clone())); };
            let value = Object::new(ctx.clone())?;
            value.set("local", array(ctx, rect.local)?)?;
            value.set("parent", array(ctx, rect.parent)?)?;
            return Ok(value.into_value());
        }
        let point = b.and_then(|value| coordinate_pair(ctx, value));
        let geometry = current.borrow().as_ref().and_then(|invocation| invocation.canvas_geometry(target));
        let result = super::staging::canvas_point(geometry, point);
        return if op == CONTAINS_POINT { result.is_some_and(|(_, contains)| contains).into_js(ctx) }
            else { result.map_or_else(|| Ok(Value::new_null(ctx.clone())), |(point, _)| array(ctx, point).map(Array::into_value)) };
    }
    if op == "getRenderTextureSize" {
        let sizes = &snapshot.render_texture_sizes;
        let size = if a.is_undefined() { entity.and_then(|entity| sizes.entities.get(&entity).copied()) }
            else { sizes.get(&crate::render_texture::native_identifier(ctx, a)?) };
        return match size { Some(size) => array(ctx, size.map(|side| side as f32)).map(Array::into_value), None => Ok(Value::new_null(ctx.clone())) };
    }
    if op == "resizeRenderTexture" {
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().unwrap();
        let parsed = (|| {
            let invalid_size = || Exception::throw_range(ctx, "InvalidRenderTextureSize");
            let width = crate::render_texture::dimension(b.as_ref().and_then(Value::as_number)).ok_or_else(invalid_size)?;
            let height = crate::render_texture::dimension(notify.as_ref().and_then(Value::as_number)).ok_or_else(invalid_size)?;
            Ok::<_, rquickjs::Error>(StagedOp::ResizeRenderTexture(crate::render_texture::native_identifier(ctx, a)?, [width, height]))
        })();
        let staged = parsed.inspect_err(|_| { invocation.invalid.get_or_insert_with(|| "invalid host write in resizeRenderTexture".into()); })?;
        invocation.stage_reload_write(Some(&staged)).map_err(|reason| reject(ctx, invocation, op, reason))?;
        invocation.ops.push(staged);
        return Ok(Value::new_undefined(ctx.clone()));
    }
    if op.starts_with("localization.") || op.starts_with("uiText.") {
        return localization::dispatch(ctx, current, op, a, b, notify, entity, &snapshot);
    }
    if op.starts_with("scene.") {
        return scene_api(ctx, current, op, a, b, &snapshot);
    }
    if op == "getInput" { return snapshot.input.to_js(ctx).map(Object::into_value); }
    if op == "findEntityByName" {
        let name = String::from_js(ctx, a)?;
        return match snapshot.find_entity_by_name(&name) {
            Some(entity) => entity_object(ctx, entity).map(Object::into_value),
            None => Ok(Value::new_null(ctx.clone())),
        };
    }
    if op == "getNodeInfo" {
        let target = canvas_target(ctx, a, entity, false, false, "node")?;
        let Some(info) = target.and_then(|target| snapshot.node_info(target)) else { return Ok(Value::new_null(ctx.clone())); };
        let children = Array::new(ctx.clone())?;
        for (index, &child) in info.children.iter().enumerate() {
            children.set(index, entity_object(ctx, child)?)?;
        }
        let value = Object::new(ctx.clone())?;
        value.set("name", info.name)?;
        value.set("parent", or_null(ctx, info.parent.map(|parent| entity_object(ctx, parent)).transpose()?)?)?;
        value.set("children", children)?;
        value.set("active", info.active)?;
        value.set("hasText", info.has_text)?;
        value.set("hasImage", info.has_image)?;
        let color = info.image_color.map(|rgba| array(ctx, rgba)).transpose()?;
        value.set("imageColor", or_null(ctx, color)?)?;
        let color = info.text_color.map(|rgba| array(ctx, rgba)).transpose()?;
        value.set("textColor", or_null(ctx, color)?)?;
        let animation = if let Some(run) = info.animation {
            let state = Object::new(ctx.clone())?;
            state.set("run", run.run.to_string())?;
            state.set("finished", run.finished)?;
            Some(state)
        } else { None };
        value.set("animation", or_null(ctx, animation)?)?;
        return Ok(value.into_value());
    }
    let level = match op {
        "info" => Some(ScriptLogLevel::Info),
        "warn" => Some(ScriptLogLevel::Warn),
        "error" => Some(ScriptLogLevel::Error),
        _ => None,
    };
    if let Some(level) = level {
        let message = String::from_js(ctx, a);
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().unwrap();
        let message = message.inspect_err(|_| {
            if overlay.is_some() { invocation.invalid.get_or_insert_with(|| format!("invalid reload log in {op}")); }
        })?;
        invocation.stage_reload_log(message.len()).map_err(|reason| reject(ctx, invocation, op, reason))?;
        if invocation.logs.len() <= LOGS_PER_FRAME { invocation.logs.push((level, truncate_utf8(message, MAX_TEXT_BYTES))); }
        return Ok(Value::new_undefined(ctx.clone()));
    }
    if matches!(op, "getDragSource" | "getDropZone") {
        let target = canvas_target(ctx, a, entity, token == 0, false, "Canvas drag and drop")?;
        return drag_drop::read(ctx, op, target.and_then(|entity| snapshot.entities.get(&entity)));
    }
    if let Some(field) = SortingGroupField::getter(op) {
        let target = canvas_target(ctx, a, entity, false, false, "SortingGroup")?;
        let Some(target) = target else { return Ok(Value::new_null(ctx.clone())); };
        let Some(state) = snapshot.entities.get(&target).and_then(|entry| entry.sorting_group.as_ref()) else {
            return Ok(Value::new_null(ctx.clone()));
        };
        let active = current.borrow();
        let pending = active.as_ref().unwrap().ops.iter().rev().find_map(|op| match op {
            StagedOp::SortingGroup(entity, write) if *entity == target => field.read_pending(ctx, write),
            _ => None,
        });
        return pending.unwrap_or_else(|| field.read(ctx, state));
    }
    if let Some(field) = GroupField::getter(op) {
        let target = canvas_target(ctx, a, entity, token == 0, false, "CanvasGroup")?;
        return field.read(ctx, target.and_then(|entity| snapshot.entities.get(&entity)?.canvas_group));
    }
    if let Some(field) = ImageFillApi::getter(op) {
        let target = canvas_target(ctx, a, entity, token == 0, false, "UiImage")?;
        return field.read(ctx, target.and_then(|entity| snapshot.entities.get(&entity)?.image_fill));
    }
    let group_field = GroupField::setter(op);
    let image_field = ImageFillApi::setter(op);
    let camera_field = CameraFollowApi::setter(op);
    if is_write(op, b.is_some()) {
        let value = b.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
        let run = (op == "replayAnimationTracked").then(crate::runtime_api::next_animation_run);
        let parsed = if let Some(run) = run {
            parse_target(ctx, a, entity).map(|target| target.filter(|entity| snapshot.entities.contains_key(entity))
                .map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::ReplayAnimationTracked(run))))
        } else if crate::drag_drop::is_write(op) {
            canvas_target(ctx, a, entity, token == 0, true, "Canvas drag and drop")
                .and_then(|target| drag_drop::write(ctx, op, target, value, notify, &snapshot))
        } else if let Some(field) = SortingGroupField::setter(op) {
            canvas_target(ctx, a, entity, token == 0, true, "SortingGroup").and_then(|target| {
                let write = field.write(ctx, value)?;
                Ok(target.filter(|entity| snapshot.entities.contains_key(entity)).map(|entity| StagedOp::SortingGroup(entity, write)))
            })
        } else if let Some(field) = group_field {
            canvas_target(ctx, a, entity, token == 0, true, "CanvasGroup").and_then(|target| {
                let write = field.write(ctx, value)?;
                Ok(target.filter(|entity| snapshot.entities.contains_key(entity)).map(|entity| StagedOp::CanvasGroup(entity, write)))
            })
        } else if op == "setImageSprite" {
            canvas_target(ctx, a, entity, token == 0, true, "UiImage").and_then(|target| {
                let command = crate::image_sprite::parse(ctx, value)?;
                Ok(target.filter(|entity| snapshot.entities.get(entity).is_some_and(|state| state.image_fill.is_some()))
                    .map(|entity| StagedOp::Runtime(entity, command)))
            })
        } else if let Some(field) = image_field {
            canvas_target(ctx, a, entity, token == 0, true, "UiImage").and_then(|target| {
                let patch = field.write(ctx, value)?;
                Ok(target.filter(|entity| snapshot.entities.get(entity).is_some_and(|state| state.image_fill.is_some())).map(|entity| StagedOp::ImageFill(entity, patch)))
            })
        } else if let Some(field) = camera_field {
            let camera = if a.is_null() { Err(Exception::throw_type(ctx, "expected a camera entity reference")) }
                else { canvas_target(ctx, a, entity, token == 0, true, "Camera Follow 2D") };
            camera.and_then(|camera| {
                let command = field.parse(ctx, value, notify, camera, |target| snapshot.entities.get(&target)?.stable_id)?;
                Ok(camera.filter(|entity| snapshot.entities.contains_key(entity))
                    .zip(command).map(|(entity, command)| StagedOp::Runtime(entity, ScriptRuntimeCommand::CameraFollow(command))))
            })
        } else if joints_2d_host::is_write(op) {
            joints_2d_host::target(ctx, a, entity).and_then(|owner| {
                let command = joints_2d_host::parse_write(ctx, op, value, owner, |body| {
                    let id = snapshot.entities.get(&body)?.stable_id?;
                    let eligible = scope.read(|world, adapter| {
                        adapter.is_runtime_scene_entity(world, body)
                            && owner.is_none_or(|owner| adapter.runtime_scene_owner(world, Some(owner)) == adapter.runtime_scene_owner(world, Some(body)))
                            && current.borrow().as_ref().is_some_and(|invocation| !super::runtime_entities::pending_destruction(world, &invocation.ops, body))
                    }).unwrap_or(false);
                    eligible.then_some(id)
                })?;
                Ok(owner.filter(|entity| snapshot.entities.contains_key(entity)).map(|entity| StagedOp::Runtime(entity, command)))
            })
        } else if joints_3d_host::is_write(op) {
            (if a.is_null() { Ok(None) } else if a.is_undefined() { Ok(entity) } else { joints_3d_host::entity_ref(ctx, a).map(Some) }).and_then(|owner| {
                let command = joints_3d_host::parse_write(ctx, op, value, owner, |body| snapshot.entities.get(&body)?.stable_id)?;
                Ok(owner.filter(|entity| snapshot.entities.contains_key(entity)).map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::Joint3D(command))))
            })
        } else if matches!(op, "setGravity2D" | "setGravity3D") {
            parse_runtime_write(ctx, op, value).map(|command| Some(StagedOp::Runtime(Entity::PLACEHOLDER, command)))
        } else if is_body_motion_write(op) {
            crate::physics_3d::entity_world_matches(&a).and_then(|matches| {
                if !matches { return Err(Exception::throw_type(ctx, "entity belongs to another world")); }
                let target = canvas_target(ctx, a, entity, false, true, "rigid body")?.filter(|entity| snapshot.entities.contains_key(entity));
                let command = parse_runtime_write(ctx, op, value)?;
                Ok(target.map(|entity| StagedOp::Runtime(entity, command)))
            })
        } else {
            parse_target(ctx, a, entity).and_then(|target| parse_write(ctx, op, target.filter(|entity| snapshot.entities.contains_key(entity)), value, notify, &snapshot, overlay.is_some()))
        };
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().unwrap();
        match parsed {
            Ok(staged) => {
                invocation.stage_reload_write(staged.as_ref()).map_err(|reason| reject(ctx, invocation, op, reason))?;
                invocation.ops.extend(staged);
            }
            Err(error) => {
                invocation.invalid.get_or_insert_with(|| format!("invalid host write in {op}"));
                return Err(error);
            }
        }
        return match run { Some(run) => run.to_string().into_js(ctx), None => Ok(Value::new_undefined(ctx.clone())) };
    }
    let target = parse_target(ctx, a, entity)?;
    if op == "isActive" { return target.is_some_and(|target| snapshot.is_active(target)).into_js(ctx); }
    let state = target.and_then(|entity| snapshot.entities.get(&entity));
    let pending = overlay.zip(target);
    match op {
        "getFixedRect" => state.and_then(|entry| entry.fixed_rect)
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |rect| array(ctx, rect.components()).map(Array::into_value)),
        "getRectRotation" => or_null(ctx, state.and_then(|entry| entry.rect_rotation)),
        "getAnchoredPosition" => state.and_then(|entry| entry.anchored_position)
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |position| array(ctx, position).map(Array::into_value)),
        "getTransform" => match pending.and_then(|(overlay, entity)| overlay.borrow().get(entity)?.transform).or_else(|| state.and_then(|entry| entry.transform)) {
            Some(transform) => transform_object(ctx, transform).map(Object::into_value),
            None => Ok(Value::new_null(ctx.clone())),
        },
        "getText" => {
            let text = pending.and_then(|(overlay, entity)| overlay.borrow().get(entity)?.text.clone());
            or_null(ctx, text.as_deref().or_else(|| state.and_then(|entry| entry.text.as_deref())))
        }
        "getButtonInteractable" => or_null(ctx, state.and_then(|entry| entry.button_interactable)),
        "getMeshRendererEnabled" => or_null(ctx, state.and_then(|entry| entry.mesh_renderer_enabled)),
        "getImageColor" => state.and_then(|entry| entry.image_color)
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |color| array(ctx, color).map(Array::into_value)),
        "getSpriteOrder" => or_null(ctx, pending.and_then(|(overlay, entity)| overlay.borrow().get(entity)?.order).or_else(|| state.and_then(|entry| entry.sprite_order))),
        "getSpriteColor" => pending.and_then(|(overlay, entity)| overlay.borrow().get(entity)?.color).or_else(|| state.and_then(|entry| entry.sprite_color))
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |color| array(ctx, color).map(Array::into_value)),
        "getCollisionMask3D" => or_null(ctx, state.and_then(|entry| entry.collision_mask_3d).map(f64::from)),
        "hasCharacterController3D" => target.is_some_and(|entity| state.is_some() && scope.has_character_controller(entity)).into_js(ctx),
        "getCharacterMovement3D" => target.filter(|_| state.is_some()).and_then(|entity| scope.character_movement(entity))
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |movement| movement.to_js(ctx)),
        "getSliderValue" => or_null(ctx, state.and_then(|entry| entry.slider_value)),
        "getToggleOn" => or_null(ctx, state.and_then(|entry| entry.toggle_on)),
        "getDropdownValue" => or_null(ctx, state.and_then(|entry| entry.dropdown_value)),
        "getBodyVelocity2D" => state.and_then(|entry| entry.body_motion)
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |motion| array(ctx, motion.velocity).map(Array::into_value)),
        "getFixedJoint2D" => state.and_then(|entry| entry.fixed_joint.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getHingeJoint2D" => state.and_then(|entry| entry.hinge_joint.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getFixedJoint3D" => state.and_then(|entry| entry.fixed_joint_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getHingeJoint3D" => state.and_then(|entry| entry.hinge_joint_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "isGrounded2D" => state.and_then(|entry| entry.body_motion).is_some_and(|motion| motion.grounded).into_js(ctx),
        "getCanvasSize" => state.and_then(|entry| entry.canvas_size)
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |size| array(ctx, size).map(Array::into_value)),
        _ => Err(Exception::throw_type(ctx, "unknown script host operation")),
    }
}

pub(super) fn is_write(op: &str, value_supplied: bool) -> bool {
    if super::runtime_entities::handles(op) { return super::runtime_entities::is_write(op); }
    if op == "hasNativeComponent" { return false; }
    if let Some(op) = op.strip_prefix("audio.") {
        return !op.starts_with("get") && !op.starts_with("is");
    }
    if let Some(op) = op.strip_prefix("quality.") {
        return op == "setLevel";
    }
    if op.starts_with("localization.") { return op == "localization.setLocale"; }
    value_supplied || op.starts_with("uiText.") || op.starts_with("set") || super::particle_emit::playback_command(op).is_some()
        || is_body_motion_write(op) || matches!(op, "moveCharacter3D" | "enableRagdoll" | "disableRagdoll" | "applyRagdollImpulse" | "emitParticles2D" | "snapCameraFollow" | "replayAnimation" | "replayAnimationTracked" | "consumeCanvasInput" | "scene.load" | "scene.loadByIndex" | "scene.setSessionValue" | "scene.storageSet" | "scene.storageClear")
}

fn scene_api<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, op: &str, value: Value<'js>, session_value: Option<Value<'js>>, snapshot: &Snapshot) -> rquickjs::Result<Value<'js>> {
    use crate::SceneSwitchTarget;
    match op {
        "scene.platform" => std::env::consts::OS.into_js(ctx),
        "scene.storageKeys" => current.borrow().as_ref().unwrap().local_keys().into_js(ctx),
        "scene.storageClear" => current.borrow_mut().as_mut().unwrap().clear_local_values().into_js(ctx),
        "scene.getSessionValue" | "scene.storageGet" => {
            let key = value.as_string().and_then(|key| key.to_string().ok());
            let active = current.borrow();
            or_null(ctx, key.as_deref().and_then(|key| {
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
            object.prop("name", rquickjs::object::Property::from(scene.name.as_str()).enumerable())?;
            object.prop("path", rquickjs::object::Property::from(scene.path.as_str()).enumerable())?;
            object.prop("buildIndex", rquickjs::object::Property::from(scene.build_index.map_or_else(|| Ok(Value::new_null(ctx.clone())), |index| index.into_js(ctx))?).enumerable())?;
            object.prop("enabledCount", rquickjs::object::Property::from(scene.enabled_count).enumerable())?;
            Ok(object.into_value())
        }
        "scene.lastError" => {
            let Some((code, message)) = &snapshot.scene_error else { return Ok(Value::new_null(ctx.clone())); };
            let object = Object::new(ctx.clone())?;
            object.prop("code", rquickjs::object::Property::from(code.as_str()).enumerable())?;
            object.prop("message", rquickjs::object::Property::from(message.as_str()).enumerable())?;
            Ok(object.into_value())
        }
        "scene.load" | "scene.loadByIndex" | "scene.loadAdditive" | "scene.loadAdditiveByIndex" | "scene.unloadAdditive" => {
            let mut active = current.borrow_mut();
            let invocation = active.as_mut().unwrap();
            invocation.request_scene_switch(|| match op {
                "scene.load" | "scene.loadAdditive" => SceneSwitchTarget::script_path(String::from_js(ctx, value).ok()?, op == "scene.loadAdditive"),
                "scene.loadByIndex" | "scene.loadAdditiveByIndex" => SceneSwitchTarget::script_index(value.as_number()?, op == "scene.loadAdditiveByIndex"),
                _ => SceneSwitchTarget::script_unload_additive(if value.is_undefined() { None } else { Some(value.as_string()?.to_string().ok()?) }),
            }).into_js(ctx)
        }
        _ => Err(Exception::throw_type(ctx, "unknown scene operation")),
    }
}

fn reject(ctx: &Ctx<'_>, invocation: &mut Invocation, op: &str, reason: &str) -> rquickjs::Error {
    invocation.invalid.get_or_insert_with(|| format!("{op}: {reason}"));
    Exception::throw_type(ctx, reason)
}

fn or_null<'js>(ctx: &Ctx<'js>, value: Option<impl IntoJs<'js>>) -> rquickjs::Result<Value<'js>> {
    value.map_or_else(|| Ok(Value::new_null(ctx.clone())), |value| value.into_js(ctx))
}

fn coordinate_pair<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> Option<[f64; 2]> {
    let pair = value.as_array()?;
    if pair.len() != 2 { return None; }
    let get = |i| match pair.get::<Value>(i) {
        Ok(value) => value.as_number(),
        Err(_) => { ctx.catch(); None }
    };
    Some([get(0)?, get(1)?])
}

pub(super) fn valid_invocation(invocation: Option<&Invocation>, token: u32) -> Option<&Invocation> {
    invocation.filter(|invocation| token == 0 || invocation.token == token)
}

pub(crate) fn canvas_target<'js>(ctx: &Ctx<'js>, value: Value<'js>, default: Option<Entity>, explicit: bool, write: bool, component: &str) -> rquickjs::Result<Option<Entity>> {
    if value.is_undefined() {
        if explicit { return Err(Exception::throw_type(ctx, &format!("ME {component} API requires a target"))); }
        return Ok(default);
    }
    if value.is_null() { return Ok(None); }
    let invalid = || {
        if write { Err(Exception::throw_type(ctx, &format!("expected a {component} entity reference"))) } else { Ok(None) }
    };
    let Some(target) = value.as_object() else { return invalid(); };
    let half = |key| -> rquickjs::Result<Option<u32>> {
        let part: Value = target.get(key)?;
        Ok(part.as_number().filter(|number| (0.0..=f64::from(u32::MAX)).contains(number) && number.fract() == 0.0).map(|number| number as u32))
    };
    let (Some(lo), Some(hi)) = (half("lo")?, half("hi")?) else { return invalid(); };
    Ok(Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32)))
}

pub(crate) fn parse_target<'js>(ctx: &Ctx<'js>, target: Value<'js>, default: Option<Entity>) -> rquickjs::Result<Option<Entity>> {
    if target.is_undefined() { return Ok(default); }
    if target.is_null() { return Ok(None); }
    let target = target.as_object().ok_or_else(|| Exception::throw_type(ctx, "expected an entity reference"))?;
    let half = |key| -> rquickjs::Result<u32> {
        let number: f64 = target.get(key)?;
        if !(0.0..=f64::from(u32::MAX)).contains(&number) || number.fract() != 0.0 {
            return Err(Exception::throw_range(ctx, "invalid entity reference"));
        }
        Ok(number as u32)
    };
    Ok(Entity::try_from_bits(u64::from(half("lo")?) | (u64::from(half("hi")?) << 32)))
}

fn parse_write<'js>(ctx: &Ctx<'js>, op: &str, target: Option<Entity>, value: Value<'js>, notify: Option<Value<'js>>, snapshot: &Snapshot, reload: bool) -> rquickjs::Result<Option<StagedOp>> {
    if matches!(op, "setSliderValue" | "setToggleOn" | "setDropdownValue" | "setDropdownOptions") {
        let (command, notify) = parse_canvas_write(ctx, op, value, notify)?;
        return Ok(target.map(|entity| StagedOp::Canvas(entity, command, notify)));
    }
    if op == "setCollisionMask3D" {
        let mask = unsigned_mask(ctx, value)?;
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::CollisionMask3D(mask))));
    }
    if op == "moveCharacter3D" {
        let displacement = finite_vector(ctx, value, "non-finite character displacement")?;
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::MoveCharacter3D(displacement))));
    }
    if op == "enableRagdoll" {
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::EnableRagdoll3D)));
    }
    if op == "disableRagdoll" {
        let blend_duration = if value.is_null() || value.is_undefined() {
            None
        } else {
            let secs = f64::from_js(ctx, value)?;
            if !secs.is_finite() || secs < 0.0 || secs > f64::from(f32::MAX) {
                return Err(Exception::throw_range(ctx, "ragdoll blendDuration must be finite and non-negative"));
            }
            Some(secs as f32)
        };
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::DisableRagdoll3D { blend_duration })));
    }
    if op == "applyRagdollImpulse" {
        let spec = Object::from_js(ctx, value)?;
        let bone_val: Value = spec.get("bone")?;
        let bone = if let Some(name) = bone_val.as_string() {
            crate::ScriptRagdollBone::Name(name.to_string()?)
        } else if let Some(idx) = bone_val.as_number() {
            if !idx.is_finite() || idx < 0.0 || idx.fract() != 0.0 || idx > usize::MAX as f64 {
                return Err(Exception::throw_range(ctx, "ragdoll bone index must be a non-negative integer"));
            }
            crate::ScriptRagdollBone::Index(idx as usize)
        } else {
            return Err(Exception::throw_type(ctx, "ragdoll bone must be a string name or integer index"));
        };
        let impulse = finite_vector::<3>(ctx, spec.get("impulse")?, "non-finite ragdoll impulse")?;
        let point_val: Value = spec.get("worldPoint")?;
        let world_point = if point_val.is_null() || point_val.is_undefined() {
            None
        } else {
            Some(finite_vector::<3>(ctx, point_val, "non-finite ragdoll worldPoint")?)
        };
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::ApplyRagdollImpulse3D { bone, impulse, world_point })));
    }
    let Some(target) = target else { return Ok(None); };
    let operation = match op {
        "setSpotLight" => {
            let light = Object::from_js(ctx, value)?;
            let inner: f32 = light.get("innerAngleDeg")?;
            let outer: f32 = light.get("outerAngleDeg")?;
            let color = checked_vector::<3>(ctx, light.get("color")?, "non-finite spot light color", true)?;
            if !inner.is_finite() || !outer.is_finite() { return Err(Exception::throw_range(ctx, "non-finite spot light angles")); }
            StagedOp::Runtime(target, ScriptRuntimeCommand::SpotLight { inner, outer, color })
        }
        "setPosition" => StagedOp::Position(target, finite_vector(ctx, value, "non-finite transform")?),
        "setAnchoredPosition" => StagedOp::AnchoredPosition(target, finite_vector(ctx, value, "non-finite anchored position")?),
        "setFixedRect" => {
            if snapshot.entities.get(&target).and_then(|entry| entry.fixed_rect).is_none() { return Ok(None); }
            let values = Array::from_js(ctx, value)?;
            if values.len() != 4 { return Err(Exception::throw_range(ctx, "expected [width, height, pivotX, pivotY]")); }
            let rect = crate::ScriptFixedRect::new([values.get(0)?, values.get(1)?, values.get(2)?, values.get(3)?])
                .ok_or_else(|| Exception::throw_range(ctx, "fixed RectTransform size or pivot out of range"))?;
            StagedOp::FixedRect(target, rect)
        }
        "setRectRotation" => {
            let degrees = f32::from_js(ctx, value)?;
            if !degrees.is_finite() { return Err(Exception::throw_range(ctx, "non-finite RectTransform rotation")); }
            StagedOp::RectRotation(target, degrees)
        }
        "setTransform" => {
            let trs = Object::from_js(ctx, value)?;
            let position: Value = trs.get("position")?;
            let position = if position.is_undefined() { trs.get("translation")? } else { position };
            StagedOp::Transform(target, LocalTransform {
                translation: finite_vector(ctx, position, "non-finite transform")?,
                rotation: finite_vector(ctx, trs.get("rotation")?, "non-finite transform")?,
                scale: finite_vector(ctx, trs.get("scale")?, "non-finite transform")?,
                ..LocalTransform::IDENTITY
            })
        }
        "setText" => {
            let text = String::from_js(ctx, value)?;
            if text.len() > MAX_TEXT_BYTES { return Err(Exception::throw_range(ctx, "text exceeds 16 KiB")); }
            StagedOp::Text(target, text)
        }
        "setSpriteOrder" => {
            let order = f64::from_js(ctx, value)?;
            if !order.is_finite() { return Err(Exception::throw_range(ctx, "non-finite sprite order")); }
            if reload && (!(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&order) || order.fract() != 0.0) {
                return Err(Exception::throw_range(ctx, "reload sprite order must be an i32 integer"));
            }
            StagedOp::SpriteOrder(target, order as i32)
        }
        "setSpriteColor" => StagedOp::SpriteColor(target, checked_vector::<4>(ctx, value, "non-finite sprite color", reload)?.map(|value| value.clamp(0.0, 1.0))),
        "setActive" => StagedOp::Active(target, bool::from_js(ctx, value)?),
        "setFixedJointConnectedBody" => {
            let binding = if value.is_null() { None } else {
                if value.is_undefined() { return Err(Exception::throw_type(ctx, "expected an entity reference")); }
                let Some(body) = parse_target(ctx, value, None)? else { return Ok(None); };
                if body == target { return Err(Exception::throw_range(ctx, "self-connected joint")); }
                let Some(stable_id) = snapshot.entities.get(&body).and_then(|body| body.stable_id) else { return Ok(None); };
                Some((body, stable_id))
            };
            StagedOp::Runtime(target, ScriptRuntimeCommand::FixedJointConnectedBody(binding))
        }
        _ => StagedOp::Runtime(target, parse_runtime_write(ctx, op, value)?),
    };
    Ok(Some(operation))
}

pub(crate) fn finite_vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, message: &str) -> rquickjs::Result<[f32; N]> {
    checked_vector(ctx, value, message, false)
}

fn checked_vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, message: &str, unit_range: bool) -> rquickjs::Result<[f32; N]> {
    let array = Array::from_js(ctx, value)?;
    if array.len() != N { return Err(Exception::throw_range(ctx, "incorrect vector length")); }
    let mut values = [0.0; N];
    for (index, slot) in values.iter_mut().enumerate() {
        let component = array.get::<f64>(index)?;
        if unit_range && !(0.0..=1.0).contains(&component) { return Err(Exception::throw_range(ctx, "reload sprite color channels must be between 0 and 1")); }
        *slot = component as f32;
        if !slot.is_finite() { return Err(Exception::throw_range(ctx, message)); }
    }
    Ok(values)
}

fn transform_object<'js>(ctx: &Ctx<'js>, transform: LocalTransform) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    let position = array(ctx, transform.translation)?;
    object.set("position", position.clone())?;
    object.set("translation", position)?;
    object.set("rotation", array(ctx, transform.rotation)?)?;
    object.set("scale", array(ctx, transform.scale)?)?;
    Ok(object)
}

#[cfg(test)]
#[test]
fn controlled_voice_debugger_classifies_audio_queries_and_writes() {
    assert!(!is_write("audio.getVoiceState2D", true));
    assert!(!is_write("audio.getVoicePosition", true));
    for op in ["playVoice2D", "loopVoice2D", "updateVoice2D", "pauseVoice2D", "resumeVoice2D", "stopVoice2D", "playVoice3D", "setVoicePitch", "fadeVoice", "seekVoice", "setVoiceSpatial"] {
        assert!(is_write(&format!("audio.{op}"), false), "{op}");
    }
}

#[cfg(test)]
#[test]
fn canvas_raycast_dispatch_is_read_only() {
    use crate::{CanvasRaycastHit, ScriptCanvasCoordinates};
    use super::{HostBridge, NoScriptHostAdapter};

    let mut world = me_ecs::World::new();
    let runner = world.spawn(LocalTransform::default()).id();
    world.insert_resource(ScriptCanvasCoordinates::new(|_, _| None).with_raycast(move |point| {
        assert_eq!(point, [84.5, 90.25]);
        vec![CanvasRaycastHit { entity: runner, canvas: runner, interactable: true }]
    }));
    let adapter = NoScriptHostAdapter;
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(runner));
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        let _bridge = host.install(&ctx).unwrap();
        ctx.globals().set("runner", entity_object(&ctx, runner).unwrap()).unwrap();
        assert!(ctx.eval::<bool, _>(r#"
            ME.setPosition(runner, [1, 2, 3]);
            const [hit] = ME.raycastCanvasAll([84.5, 90.25]);
            hit.entity.lo === runner.lo && hit.entity.hi === runner.hi &&
                hit.canvas.lo === runner.lo && hit.canvas.hi === runner.hi && hit.interactable &&
                [undefined, ["84", 90], [1e100, 90], [84], [84, 90, 0]]
                    .every(point => ME.raycastCanvasAll(point).length === 0)
        "#).unwrap());
    });
    let invocation = host.finish();
    assert_eq!(invocation.operation_count(), 1);
    assert!(invocation.invalid().is_none());
    assert!(invocation.logs.is_empty());
}
