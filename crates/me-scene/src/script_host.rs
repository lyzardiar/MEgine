//! Authored scene access shared by the Editor and Player script sessions.

use crate::{DropdownOption, SceneName, UiButton, UiCanvas, UiDropdown, UiSlider, UiText, UiToggle, animation_2d::AnimationRuntime2D, normalize_dropdown_value, normalize_slider, record_keys::record_id};
use me_base::Vec2;
use me_ecs::{DetectChangesMut, Entity, ParentEntity, World};
use me_physics::{OneWayPlatform2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, RigidBody2D};
use me_render::{Light2D, Light2DKind, SpriteRenderer};
use me_script::{CanvasControlCommand, CanvasControlValue, CanvasValueChange, ScriptBodyMotion2D, ScriptCanvasState, ScriptGameInput, ScriptHostAdapter, ScriptOneWaySupport2D, ScriptRuntimeCommand};

pub struct SceneScriptHost;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasGroup;
    use me_ecs::{LocalTransform, SceneActive, WorldTransform};
    use me_physics::Collider2D;
    use me_script::{CanvasGroupState, CanvasGroupWrite};

    #[test]
    fn one_way_runtime_commands_apply_and_revalidate_live_scene() {
        use ScriptRuntimeCommand::{AllowOneWayPassThrough2D, ClearOneWayPassThrough2D};
        let mut world = World::new();
        world.insert_resource(PhysicsWorld2D::default());
        let host = SceneScriptHost;
        let actor = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default())).id();
        let parent = world.spawn(SceneActive(true)).id();
        let platform = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default(), OneWayPlatform2D::default(), ParentEntity(parent))).id();
        let accepts = |world: &World| world.resource::<PhysicsWorld2D>().is_one_way_pass_through_active(platform, actor);
        let request = |world: &mut World| host.apply_runtime_command(world, actor, AllowOneWayPassThrough2D { platform: Some(platform), duration_sec: 0.0 });
        assert_eq!(host.one_way_support_2d(&world, actor), ScriptOneWaySupport2D::Actor);
        assert_eq!(host.one_way_support_2d(&world, platform), ScriptOneWaySupport2D::Platform);
        request(&mut world);
        assert!(accepts(&world));
        host.apply_runtime_command(&mut world, actor, ClearOneWayPassThrough2D);
        assert!(!accepts(&world));

        world.get_mut::<Collider2D>(actor).unwrap().is_sensor = true;
        request(&mut world);
        assert!(!accepts(&world));
        world.get_mut::<Collider2D>(actor).unwrap().is_sensor = false;
        world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = false;
        request(&mut world);
        assert!(!accepts(&world));
        world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = true;
        world.get_mut::<SceneActive>(parent).unwrap().0 = false;
        request(&mut world);
        assert!(!accepts(&world));

        assert!(world.despawn(platform));
        let replacement = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default(), OneWayPlatform2D::default())).id();
        request(&mut world);
        let physics = world.resource::<PhysicsWorld2D>();
        assert!(!physics.is_one_way_pass_through_active(platform, actor));
        assert!(!physics.is_one_way_pass_through_active(replacement, actor));
    }

    #[test]
    fn canvas_group_adapter_normalizes_attached_group_and_preserves_noop_change_tick() {
        let mut world = World::new();
        let group = world.spawn(CanvasGroup { alpha: -0.0, ..CanvasGroup::default() }).id();
        let plain = world.spawn_empty().id();
        let host = SceneScriptHost;
        assert_eq!(host.get_canvas_group(&world, group).unwrap().alpha.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(-0.0)), Some(true));
        assert_eq!(host.get_canvas_group(&world, group).unwrap().alpha.to_bits(), 0);
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(-f64::MAX as f32)), Some(false));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(f64::MAX as f32)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Interactable(false)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::BlocksRaycasts(false)), Some(true));
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::IgnoreParentGroups(true)), Some(true));
        assert_eq!(host.get_canvas_group(&world, group), Some(CanvasGroupState { alpha: 1.0, interactable: false, blocks_raycasts: false, ignore_parent_groups: true }));
        world.clear_trackers();
        assert_eq!(host.apply_canvas_group(&mut world, group, CanvasGroupWrite::Alpha(2.0)), Some(false));
        assert_eq!(world.query_filtered::<Entity, me_ecs::Changed<CanvasGroup>>().iter(&world).count(), 0);
        assert_eq!(host.apply_canvas_group(&mut world, plain, CanvasGroupWrite::Alpha(0.2)), None);
        assert!(host.get_canvas_group(&world, plain).is_none());
    }
}

impl ScriptHostAdapter for SceneScriptHost {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<SceneName>(entity).map(|name| name.0.as_str())
    }

    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> {
        world.get_entity(entity).ok().map(|_| record_id(world, entity))
    }

    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<UiText>(entity).map(|text| text.text.as_str())
    }

    fn get_sprite_order(&self, world: &World, entity: Entity) -> Option<i32> {
        world.get::<SpriteRenderer>(entity).map(|sprite| sprite.order_in_layer)
    }

    fn set_text(&self, world: &mut World, entity: Entity, value: String) {
        if let Some(mut text) = world.get_mut::<UiText>(entity) { text.text = value; }
    }

    fn set_sprite_order(&self, world: &mut World, entity: Entity, order: i32) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.order_in_layer = order; }
    }

    fn set_sprite_color(&self, world: &mut World, entity: Entity, rgba: [f32; 4]) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.color = rgba; }
    }

    fn get_canvas_group(&self, world: &World, entity: Entity) -> Option<me_script::CanvasGroupState> {
        let group = world.get::<crate::CanvasGroup>(entity)?;
        Some(me_script::CanvasGroupState { alpha: group.alpha, interactable: group.interactable, blocks_raycasts: group.blocks_raycasts, ignore_parent_groups: group.ignore_parent_groups })
    }

    fn apply_canvas_group(&self, world: &mut World, entity: Entity, write: me_script::CanvasGroupWrite) -> Option<bool> {
        let mut group = world.get_mut::<crate::CanvasGroup>(entity)?;
        let mut next = *group;
        use me_script::CanvasGroupWrite;
        match write {
            CanvasGroupWrite::Alpha(value) => next.alpha = value,
            CanvasGroupWrite::Interactable(value) => next.interactable = value,
            CanvasGroupWrite::BlocksRaycasts(value) => next.blocks_raycasts = value,
            CanvasGroupWrite::IgnoreParentGroups(value) => next.ignore_parent_groups = value,
        }
        let next = next.normalized();
        if next == *group && next.alpha.to_bits() == group.alpha.to_bits() { return Some(false); }
        *group = next;
        Some(true)
    }

    fn get_slider_value(&self, world: &World, entity: Entity) -> Option<f32> { Some(world.get::<UiSlider>(entity)?.effective_values().effective_value) }

    fn get_toggle_on(&self, world: &World, entity: Entity) -> Option<bool> { Some(world.get::<UiToggle>(entity)?.is_on) }

    fn get_dropdown_value(&self, world: &World, entity: Entity) -> Option<i32> { Some(world.get::<UiDropdown>(entity)?.effective_value()) }

    fn get_body_motion_2d(&self, world: &World, entity: Entity) -> Option<ScriptBodyMotion2D> {
        let body = world.get::<RigidBody2D>(entity)?;
        if !body.enabled || body.kind != me_physics::BodyKind::Dynamic { return None; }
        let physics = world.get_resource::<PhysicsWorld2D>()?;
        let velocity = physics.body_velocity(entity).map_or(body.linear_velocity, |velocity| velocity.to_array());
        Some(ScriptBodyMotion2D { velocity, grounded: physics.body_grounded(entity) })
    }

    fn one_way_support_2d(&self, world: &World, entity: Entity) -> ScriptOneWaySupport2D {
        if !world.contains_resource::<PhysicsWorld2D>() || !PhysicsWorld2D::can_allow_one_way_pass_through(world, entity, None, 0.0) {
            return ScriptOneWaySupport2D::Unsupported;
        }
        if world.get::<OneWayPlatform2D>(entity).is_some_and(|platform| platform.enabled) {
            ScriptOneWaySupport2D::Platform
        } else {
            ScriptOneWaySupport2D::Actor
        }
    }

    fn trigger_enters_2d(&self, world: &World, cursor: &mut usize) -> Vec<(Entity, Entity)> {
        let Some(events) = world.get_resource::<PhysicsEvents2D>() else { return Vec::new(); };
        let start = (*cursor).min(events.triggers.len());
        *cursor = events.triggers.len();
        events.triggers[start..].iter().filter(|event| event.kind == PhysicsEventKind::Enter).map(|event| (event.sensor, event.other)).collect()
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        use ScriptRuntimeCommand::*;
        match command {
            BodyVelocity2D(velocity) => {
                if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.set_body_velocity(entity, Vec2::from_array(velocity)); }
            }
            BodyFrozen2D(frozen) => {
                if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.set_body_frozen(entity, frozen); }
            }
            AllowOneWayPassThrough2D { platform, duration_sec } => {
                world.try_resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
                    if physics.bypass_change_detection().allow_one_way_pass_through(world, entity, platform, duration_sec) { physics.set_changed(); }
                });
            }
            ClearOneWayPassThrough2D => {
                if !PhysicsWorld2D::can_allow_one_way_pass_through(world, entity, None, 0.0) { return; }
                if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>()
                    && physics.bypass_change_detection().clear_one_way_pass_through(entity) {
                    physics.set_changed();
                }
            }
            AnimatorFloat(name, value) => {
                if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() && let Some(animator) = runtime.animator_mut(entity) {
                    animator.set_float(&name, value);
                }
            }
            AnimatorBool(name, value) => {
                if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() && let Some(animator) = runtime.animator_mut(entity) {
                    animator.set_bool(&name, value);
                }
            }
            AnimationPaused(true) => {
                if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() { runtime.pause_player(entity); }
            }
            AnimationPaused(false) => {
                if let Some(mut runtime) = world.get_resource_mut::<AnimationRuntime2D>() { runtime.resume_player(entity); }
            }
            LightIntensity2D(intensity) => {
                if let Some(mut light) = world.get_mut::<Light2D>(entity) { light.intensity = intensity; }
            }
            LightOuterRadius2D(radius) => {
                if let Some(mut light) = world.get_mut::<Light2D>(entity) && light.kind == Light2DKind::Point {
                    light.outer_radius = radius.max(light.inner_radius);
                }
            }
            LightShadows2D(enabled) => {
                if let Some(mut light) = world.get_mut::<Light2D>(entity) { light.shadows_enabled = enabled; }
            }
            ButtonInteractable(interactable) => {
                if let Some(mut button) = world.get_mut::<UiButton>(entity) { button.interactable = interactable; }
            }
            TextColor(color) => {
                if let Some(mut text) = world.get_mut::<UiText>(entity) { text.color = color; }
            }
            GridColumns(columns) => {
                if let Some(mut layout) = world.get_mut::<crate::UiLayoutGroup>(entity) && let crate::LayoutGroupKind::Grid(grid) = &mut layout.kind {
                    grid.constraint = if columns == 0 { crate::GridConstraint::Flexible } else { crate::GridConstraint::FixedColumnCount(columns) };
                }
            }
            GridSpacing(spacing) => {
                if let Some(mut layout) = world.get_mut::<crate::UiLayoutGroup>(entity) && let crate::LayoutGroupKind::Grid(grid) = &mut layout.kind {
                    grid.spacing = spacing;
                }
            }
            CanvasInputEnabled(enabled) if world.get::<UiCanvas>(entity).is_some() => {
                world.entity_mut(entity).entry::<ScriptCanvasState>().or_default().into_mut().input_enabled = enabled;
            }
            CanvasModal(panel) if world.get::<UiCanvas>(entity).is_some() && panel.is_none_or(|panel| is_canvas_descendant(world, panel, entity)) => {
                world.entity_mut(entity).entry::<ScriptCanvasState>().or_default().into_mut().modal = panel;
                if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.consume_edges(); }
            }
            CanvasFocus(target) if world.get::<UiCanvas>(entity).is_some() && target.is_none_or(|target| is_canvas_descendant(world, target, entity)) => {
                world.entity_mut(entity).entry::<ScriptCanvasState>().or_default().into_mut().focus_request = Some(target);
            }
            _ => {}
        }
    }

    fn apply_canvas_control(&self, world: &mut World, entity: Entity, command: CanvasControlCommand) -> Vec<CanvasValueChange> {
        let value = match command {
            CanvasControlCommand::SetSliderValue(raw) => {
                let Some(mut slider) = world.get_mut::<UiSlider>(entity) else { return Vec::new(); };
                let old = slider.effective_values().effective_value;
                let value = normalize_slider(slider.min_value, slider.max_value, slider.whole_numbers, raw, slider.step_size).effective_value;
                slider.value = value;
                if (value - old).abs() <= 1e-6 { return Vec::new(); }
                CanvasControlValue::Slider(value)
            }
            CanvasControlCommand::SetToggleOn(is_on) => return crate::toggle_group::set_toggle_on(world, entity, is_on, true).into_iter()
                .map(|change| CanvasValueChange { entity: change.entity, value: CanvasControlValue::Toggle(change.is_on) }).collect(),
            CanvasControlCommand::SetDropdownValue(raw) => {
                let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) else { return Vec::new(); };
                let old = dropdown.effective_value();
                let index = normalize_dropdown_value(raw, dropdown.options.len());
                dropdown.value = index;
                if index == old { return Vec::new(); }
                CanvasControlValue::Dropdown { index, option_text: dropdown.options.get(index as usize).map_or_else(String::new, |option| option.text.clone()) }
            }
            CanvasControlCommand::SetDropdownOptions(options) => {
                if let Some(mut dropdown) = world.get_mut::<UiDropdown>(entity) {
                    dropdown.options = options.into_iter().map(|option| DropdownOption {
                        text: option.text, interactable: option.interactable, sprite_guid: option.sprite_guid,
                        sprite_path: option.sprite_path, sprite_slice_id: option.sprite_slice_id,
                    }).collect();
                    dropdown.value = dropdown.effective_value();
                }
                return Vec::new();
            }
        };
        vec![CanvasValueChange { entity, value }]
    }
}

fn is_canvas_descendant(world: &World, mut entity: Entity, canvas: Entity) -> bool {
    for _ in 0..world.entities().len() {
        let Some(parent) = world.get::<ParentEntity>(entity) else { return false; };
        if parent.0 == canvas { return true; }
        if world.get::<UiCanvas>(parent.0).is_some() { return false; }
        entity = parent.0;
    }
    false
}
