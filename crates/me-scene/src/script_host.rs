//! Authored scene access shared by the Editor and Player script sessions.

use crate::{DropdownOption, SceneName, UiCanvas, UiDropdown, UiImage, UiSlider, UiText, UiToggle, animation_2d::AnimationRuntime2D, normalize_dropdown_value, normalize_slider, record_keys::record_id};
use me_base::Vec2;
#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
use me_audio::{AudioEngine, MixerCurve};
#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
use me_audio::{AudioSource, MixerGroupId, MixerGroupRef};
#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
use me_base::AssetGuid;
use me_ecs::{Entity, SceneRecordId, World, bevy_ecs::world::EntityRef};
use me_physics::{FixedJoint2D, HingeJoint2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding};
use me_render::SpriteRenderer;
use me_script::localization_api::{BindingWrite, Param};
use me_script::{ScriptFixedRect, CanvasControlCommand, CanvasControlValue, CanvasValueChange, ScriptBodyMotion2D, ScriptFixedJoint2D, ScriptHingeJoint2D, ScriptHostAdapter, ScriptImageFillPatch, ScriptImageFillState, ScriptOneWaySupport2D, ScriptRuntimeCommand};
#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
use me_script::{ScriptAudioCommand, ScriptAudioGroup};
#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
use me_script::{ScriptAudioCurve, ScriptVoice, ScriptVoiceAction, ScriptVoiceState};

mod drag_drop;
mod physics_2d_queries;
mod physics_3d;
mod joints_3d;
mod ragdoll_3d;
mod native_components;
pub use native_components::has_script_component;
mod runtime_commands;
mod snapshot_access;
mod virtual_list;
#[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
mod runtime_entities;
#[cfg(test)]
mod tests;
#[cfg(all(test, not(target_arch = "wasm32"), feature = "native-audio"))]
mod audio_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod ignore_collision_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod point_velocity_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod image_sprite_tests;

pub struct SceneScriptHost;

/// An opt-in queue for renderers that cache the scene's initial Canvas Sprite bindings.
#[derive(Default, me_ecs::Resource)]
pub struct ScriptImageSpriteChanges(pub std::collections::BTreeSet<Entity>);

impl SceneScriptHost {
    /// Preflight the Prefabs in the package index before starting the script session.
    #[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
    pub fn prepare_mounted_prefabs(world: &mut World, vfs: &me_platform::Vfs, paths: &[String]) -> Result<(), String> {
        runtime_entities::prepare_mounted(world, vfs, paths)
    }

    pub fn invalidate_deactivated_particle_targets(world: &mut World, entity: Entity) {
        for emitter in crate::transaction::particle_2d_transaction::emitters_under(world, entity) {
            me_vfx::invalidate_particle_script_emit_target_2d(world, emitter);
        }
    }
    pub fn reset_canvas_drop_counts(world: &mut World) { world.remove_resource::<drag_drop::CanvasDropRuntimeCounts>(); }

    pub fn publish_canvas_drop_count(world: &mut World, zone: Entity, count: u32) {
        world.get_resource_or_insert_with(drag_drop::CanvasDropRuntimeCounts::default).0.insert(zone, count);
    }
}

#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
fn set_source_output_group(world: &mut World, entity: Entity, group: Option<ScriptAudioGroup>) {
    let next = group.map(|group| MixerGroupRef { id: MixerGroupId(group.id), name_hint: group.name });
    if let Some(mut source) = world.get_mut::<AudioSource>(entity) && source.output_group != next { source.output_group = next; }
}

impl ScriptHostAdapter for SceneScriptHost {
    #[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
    fn prepare_runtime_prefabs(&self, world: &mut World, project: &std::path::Path) { runtime_entities::begin(world, project); }
    #[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
    fn teardown_runtime_prefabs(&self, world: &mut World) { runtime_entities::end(world); }
    #[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
    fn prepare_prefab_spawn(&self, world: &World, path: &str, parent: Option<Entity>, offset: [f32; 3], caller: Option<Entity>) -> Result<me_script::PreparedScriptPrefab, String> {
        runtime_entities::prepare_spawn(world, path, parent, offset, caller)
    }
    fn is_runtime_scene_entity(&self, world: &World, entity: Entity) -> bool { crate::format::authored_scene_entity(world, entity) }
    #[cfg(not(target_arch = "wasm32"))]
    fn remove_runtime_entities(&self, world: &mut World, entities: &std::collections::HashSet<Entity>) { crate::scene_switch::resources::remove_scene(world, entities); }
    #[cfg(not(target_arch = "wasm32"))]
    fn runtime_structure_changed(&self, world: &mut World) {
        crate::hierarchy::update_hierarchy_order(world);
        crate::scene_switch::resources::synchronize(world);
        me_script::ScriptCanvasLayoutSource::invalidate(world);
        me_script::ScriptCanvasCoordinates::invalidate(world);
    }
    fn snapshot_access(&self, world: &World, archetype: &bevy_ecs::archetype::Archetype) -> me_script::ScriptSnapshotAccess {
        snapshot_access::fields(world, archetype)
    }

    fn get_animation_run(&self, world: &World, entity: Entity) -> Option<me_script::ScriptAnimationRun> {
        let player = world.get::<crate::AnimationPlayer2D>(entity)?;
        world.get_resource::<AnimationRuntime2D>()?.tracked_run(entity, player)
    }
    fn get_collider_ref_2d(&self, world: &World, entity: Entity) -> Option<String> {
        Some(world.get_resource::<PhysicsWorld2D>()?.get_collider_ref_2d(world, entity)?.to_token())
    }

    fn ignore_collision_2d(&self, world: &World, a: &str, b: &str, ignore: bool) -> bool {
        let (Some(a), Some(b)) = (me_physics::ColliderRef2D::from_token(a), me_physics::ColliderRef2D::from_token(b)) else { return false; };
        world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.ignore_collision_2d(world, a, b, ignore))
    }

    fn check_particle_emit_2d(&self, world: &World, target: Entity, staged: usize) -> Result<me_vfx::ParticleScriptEmitTarget2D, me_vfx::ParticleScriptEmitResult2D> {
        me_vfx::check_particle_script_emit_2d(world, target, staged)
    }

    fn commit_particle_emit_2d(&self, world: &mut World, entity: Entity, target: me_vfx::ParticleScriptEmitTarget2D, count: u32) {
        me_vfx::commit_particle_script_emit_2d(world, entity, target, count);
    }

    fn entity_deactivated(&self, world: &mut World, entity: Entity) {
        Self::invalidate_deactivated_particle_targets(world, entity);
    }
    fn is_canvas(&self, world: &World, entity: Entity) -> bool { world.get::<UiCanvas>(entity).is_some() }

    #[cfg(feature = "navigation")]
    fn navigation_mesh(&self, world: &World) -> Option<std::sync::Arc<me_nav::NavMesh3D>> {
        crate::navigation::registry::published_navigation(world).mesh
    }

    #[cfg(feature = "navigation")]
    fn navigation_links(&self, world: &World) -> std::sync::Arc<[me_nav::NavLinkEdge3D]> {
        crate::navigation::registry::published_navigation(world).edges
    }

    #[cfg(feature = "navigation")]
    fn navigation_agent(&self, world: &World, entity: Entity) -> Option<me_script::ScriptAgentStatus3D> {
        let agent = world.get::<crate::NavAgent3D>(entity)?;
        let runtime = world.get::<crate::NavAgentRuntime3D>(entity);
        let mut status = me_script::ScriptAgentStatus3D { enabled: agent.enabled, state: crate::AgentState::Stopped, path_status: None,
            has_path: false, velocity: [0.0; 3], speed: 0.0, remaining_distance: 0.0, destination: None, waypoint_count: 0, current_waypoint_index: 0 };
        if let Some(runtime) = runtime {
            status.state = runtime.state;
            status.path_status = runtime.last_path_status;
            status.has_path = !runtime.waypoints.is_empty();
            status.velocity = runtime.velocity.to_array();
            status.speed = runtime.current_speed;
            status.remaining_distance = runtime.remaining_distance;
            status.destination = runtime.destination.map(|goal| goal.to_array());
            status.waypoint_count = runtime.waypoints.len() as u32;
            status.current_waypoint_index = if status.has_path { (runtime.current_segment + 1).min(runtime.waypoints.len() - 1) as u32 } else { 0 };
        }
        Some(status)
    }

    fn prepare_navigation_3d(&self, world: &mut World, project: &std::path::Path, editor: bool) {
        crate::navigation::begin_navigation_play(world, project, editor);
    }

    fn teardown_navigation_3d(&self, world: &mut World) { crate::navigation::end_navigation_play(world); }

    fn virtual_list_count(&self, world: &World, list: Entity) -> Option<usize> { virtual_list::count(world, list) }
    fn virtual_list_keys(&self, world: &World, list: Entity) -> Option<std::collections::HashSet<String>> { virtual_list::keys(world, list) }
    fn virtual_row_identity(&self, world: &World, target: Entity) -> Option<me_script::virtual_list_api::ScriptVirtualRowIdentity> { virtual_list::identity(world, target) }
    fn find_virtual_row_child(&self, world: &World, row: Entity, name: &str) -> Option<Entity> { virtual_list::find_child(world, row, name) }
    fn apply_virtual_list(&self, world: &mut World, list: Entity, command: me_script::virtual_list_api::VirtualListCommand) -> bool { virtual_list::apply(world, list, command) }
    fn virtual_row_password_mask(&self, world: &World, control: Entity, text: &str) -> Option<String> { virtual_list::password_mask(world, control, text) }
    fn get_drag_source(&self, world: &World, entity: Entity) -> Option<me_script::ScriptDragSourceState> { drag_drop::source(world, entity) }
    fn get_drop_zone(&self, world: &World, entity: Entity) -> Option<me_script::ScriptDropZoneState> { drag_drop::zone(world, entity) }
    fn apply_canvas_drag(&self, world: &mut World, entity: Entity, write: me_script::ScriptCanvasDragWrite) -> bool { drag_drop::write(world, entity, write) }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn resolve_audio_group(&self, world: &World, key: &str) -> Option<ScriptAudioGroup> {
        let group = world.get_non_send::<AudioEngine>()?.mixer_group(key)?;
        Some(ScriptAudioGroup { id: group.id.0, name: group.name_hint })
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn audio_group_state(&self, world: &World, id: AssetGuid) -> Option<(f32, bool)> {
        let engine = world.get_non_send::<AudioEngine>()?;
        let id = MixerGroupId(id);
        Some((engine.mixer_group_volume(id)?, engine.mixer_group_muted(id)?))
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn resolve_audio_snapshot(&self, world: &World, key: &str) -> Option<AssetGuid> {
        let (id, _) = world.get_non_send::<AudioEngine>()?.mixer_snapshot(key)?;
        Some(id.0)
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn active_audio_snapshot(&self, world: &World) -> Option<(String, AssetGuid, bool)> {
        let engine = world.get_non_send::<AudioEngine>()?;
        let (id, name) = engine.active_mixer_snapshot();
        Some((name.into(), id.0, engine.is_snapshot_transitioning()))
    }

    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn resolve_audio_group(&self, world: &World, key: &str) -> Option<ScriptAudioGroup> {
        let (id, name) = world.get_resource::<crate::WebMixer>()?.resolve_group(key)?;
        Some(ScriptAudioGroup { id: id.0, name: name.to_owned() })
    }

    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn audio_group_state(&self, world: &World, id: AssetGuid) -> Option<(f32, bool)> {
        world.get_resource::<crate::WebMixer>()?.group_state(MixerGroupId(id))
    }

    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn resolve_audio_snapshot(&self, world: &World, key: &str) -> Option<AssetGuid> {
        Some(world.get_resource::<crate::WebMixer>()?.resolve_snapshot(key)?.0)
    }

    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn active_audio_snapshot(&self, world: &World) -> Option<(String, AssetGuid, bool)> {
        let (id, name, transitioning) = world.get_resource::<crate::WebMixer>()?.active_snapshot();
        Some((name.to_owned(), id.0, transitioning))
    }

    #[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
    fn audio_source_group(&self, world: &World, entity: Entity) -> Option<Option<AssetGuid>> {
        #[cfg(target_arch = "wasm32")]
        world.get_resource::<crate::WebMixer>()?;
        Some(world.get::<AudioSource>(entity)?.output_group.as_ref().map(|group| group.id.0))
    }

    #[cfg(target_arch = "wasm32")]
    fn can_stage_web_one_shot_2d(&self, world: &World, entity: Entity, staged: usize) -> bool {
        crate::web_audio::can_stage(world, entity, staged)
    }

    #[cfg(target_arch = "wasm32")]
    fn apply_web_one_shot_2d(&self, world: &mut World, entity: Entity, volume_scale: f32) {
        crate::web_audio::enqueue(world, entity, volume_scale);
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn audio_clip_duration_2d(&self, world: &World, entity: Entity) -> Option<f64> {
        let source = world.get::<AudioSource>(entity)?;
        if source.spatial || !crate::audio_listener::listener_hierarchy_active(world, entity) { return None; }
        world.get_non_send::<AudioEngine>()?.source_clip_duration(source)
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn audio_voice_state(&self, world: &World, key: &ScriptVoice) -> ScriptVoiceState {
        let state = world.get_non_send::<AudioEngine>()
            .and_then(|engine| engine.controlled_voice(&key.owner, key.slot));
        match state {
            Some((_, me_audio::PlaybackState::Playing)) => ScriptVoiceState::Playing,
            Some((_, me_audio::PlaybackState::Paused)) => ScriptVoiceState::Paused,
            _ => ScriptVoiceState::Stopped,
        }
    }

    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, group) = command {
            set_source_output_group(world, entity, group);
            return;
        }
        let Some(mut mixer) = world.get_resource_mut::<crate::WebMixer>() else { return; };
        match command {
            ScriptAudioCommand::SetVolume(id, volume, fade) => mixer.set_volume(MixerGroupId(id), volume, fade),
            ScriptAudioCommand::SetMute(id, muted, fade) => mixer.set_mute(MixerGroupId(id), muted, fade),
            ScriptAudioCommand::Transition(id, duration, curve) => mixer.transition(me_audio::MixerSnapshotId(id), duration, curve),
            ScriptAudioCommand::SetSourceGroup(..) => unreachable!("source group handled before borrowing WebMixer"),
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(feature = "native-audio")))]
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, group) = command { set_source_output_group(world, entity, group); }
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, group) = command {
            set_source_output_group(world, entity, group);
            return;
        }
        let shot = if let ScriptAudioCommand::PlayOneShot2D(entity, _)
            | ScriptAudioCommand::Voice2D(_, ScriptVoiceAction::Play(entity, ..)) = &command {
            if self.audio_clip_duration_2d(world, *entity).is_none() { return; }
            world.get::<AudioSource>(*entity).cloned()
        } else { None };
        let Some(mut engine) = world.get_non_send_mut::<AudioEngine>() else { return; };
        let result = match command {
            ScriptAudioCommand::PlayOneShot2D(_, gain) => {
                let Some(source) = shot else { return; };
                if gain == 0.0 || source.volume == 0.0 { return; }
                engine.play_one_shot_2d(&source, gain).map(|_| ())
            }
            ScriptAudioCommand::Voice2D(key, action) => {
                if let ScriptVoiceAction::Play(_, volume, looping) = action {
                    let Some(source) = shot else { return; };
                    engine.play_controlled_2d(&key.owner, key.slot, &source, volume, looping)
                } else {
                    let Some((id, _)) = engine.controlled_voice(&key.owner, key.slot) else { return; };
                    match action {
                        ScriptVoiceAction::Update(volume, looping) => engine.update_controlled_2d(id, volume, looping),
                        ScriptVoiceAction::Pause => { engine.pause_voice(id); Ok(()) }
                        ScriptVoiceAction::Resume => { engine.resume_voice(id); Ok(()) }
                        ScriptVoiceAction::Stop => { engine.stop_voice(id); Ok(()) }
                        ScriptVoiceAction::Play(..) => unreachable!(),
                    }
                }
            }
            ScriptAudioCommand::SetVolume(id, volume, fade) => engine.set_mixer_group_volume(MixerGroupId(id), volume, fade),
            ScriptAudioCommand::SetMute(id, muted, fade) => engine.set_mixer_group_muted(MixerGroupId(id), muted, fade),
            ScriptAudioCommand::Transition(id, duration, curve) => {
                let curve = match curve { ScriptAudioCurve::Linear => MixerCurve::LinearAmplitude, ScriptAudioCurve::SmoothStep => MixerCurve::SmoothStep, ScriptAudioCurve::EqualPower => MixerCurve::EqualPower };
                engine.transition_to_snapshot(&id.to_string(), duration, curve)
            }
            ScriptAudioCommand::SetSourceGroup(..) => unreachable!("source group handled before borrowing AudioEngine"),
        };
        if let Err(error) = result { tracing::warn!(%error, "validated script audio command failed to commit"); }
    }

    fn snapshot_entity_name<'w>(&self, _world: &'w World, row: EntityRef<'w>) -> Option<&'w str> {
        row.get::<SceneName>().map(|name| name.0.as_str())
    }

    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<SceneName>(entity).map(|name| name.0.as_str())
    }

    fn get_anchored_position(&self, world: &World, entity: Entity) -> Option<[f32; 2]> {
        Some(world.get::<crate::RectTransform>(entity)?.anchored_position)
    }

    fn get_fixed_rect(&self, world: &World, entity: Entity) -> Option<ScriptFixedRect> {
        let rect = world.get::<crate::RectTransform>(entity)?;
        if rect.anchor_min != rect.anchor_max { return None; }
        let [width, height] = rect.size_delta;
        let [x, y] = rect.pivot;
        ScriptFixedRect::new([width, height, x, y].map(f64::from))
    }

    fn set_fixed_rect(&self, world: &mut World, entity: Entity, value: ScriptFixedRect) -> bool {
        let Some(mut rect) = world.get_mut::<crate::RectTransform>(entity) else { return false; };
        let [width, height, x, y] = value.components();
        if rect.anchor_min != rect.anchor_max || (rect.size_delta == [width, height] && rect.pivot == [x, y]) {
            return false;
        }
        rect.size_delta = [width, height];
        rect.pivot = [x, y];
        true
    }

    fn get_rect_rotation(&self, world: &World, entity: Entity) -> Option<f32> {
        Some(world.get::<crate::RectTransform>(entity)?.rotation_degrees)
    }

    fn set_rect_rotation(&self, world: &mut World, entity: Entity, degrees: f32) -> bool {
        let Some(mut rect) = world.get_mut::<crate::RectTransform>(entity) else { return false; };
        if !degrees.is_finite() || rect.rotation_degrees == degrees { return false; }
        rect.rotation_degrees = degrees;
        true
    }

    fn set_anchored_position(&self, world: &mut World, entity: Entity, position: [f32; 2]) -> bool {
        let Some(mut rect) = world.get_mut::<crate::RectTransform>(entity) else { return false; };
        if rect.anchored_position == position { return false; }
        rect.anchored_position = position;
        true
    }

    fn snapshot_entity_stable_id(&self, _world: &World, row: EntityRef<'_>) -> Option<u64> {
        Some(row.get::<SceneRecordId>().map_or_else(|| row.id().to_bits(), |id| id.0))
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

    fn get_sprite_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        world.get::<SpriteRenderer>(entity).map(|sprite| sprite.color)
    }

    fn supports_localization(&self, world: &World, entity: Entity) -> bool { world.get::<UiText>(entity).is_some() }

    fn localization_enabled(&self, world: &World, entity: Entity) -> bool {
        world.get::<crate::LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled)
    }

    fn apply_localized_text(&self, world: &mut World, entity: Entity, write: BindingWrite) -> bool {
        use crate::{LocalizedParamValue, LocalizedTextBinding};
        if !self.supports_localization(world, entity) { return false; }
        let old = world.get::<LocalizedTextBinding>(entity);
        let mut binding = old.cloned().unwrap_or_default();
        match write {
            BindingWrite::Key(key) => {
                if binding.key != key || key.is_empty() { binding.entry_id = None; }
                binding.key = key;
                binding.enabled = true;
            }
            BindingWrite::Param(name, param) => {
                let value = match param {
                    Param::Text(text) => LocalizedParamValue::Text(text),
                    Param::Int(value) => LocalizedParamValue::Int(value),
                    Param::Float { value, precision } => LocalizedParamValue::Float { value, precision },
                };
                binding.params.insert(name, value);
            }
            BindingWrite::ClearParams => {
                if binding.params.is_empty() { return false; }
                binding.params.clear();
            }
        }
        if old == Some(&binding) { return false; }
        world.entity_mut(entity).insert(binding);
        true
    }

    fn set_text(&self, world: &mut World, entity: Entity, value: String) { crate::localization::set_literal_text(world, entity, value); }

    fn set_sprite_order(&self, world: &mut World, entity: Entity, order: i32) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.order_in_layer = order; }
    }

    fn set_sprite_color(&self, world: &mut World, entity: Entity, rgba: [f32; 4]) {
        if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.color = rgba; }
    }

    fn get_image_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        Some(crate::normalize_state_color(world.get::<UiImage>(entity)?.color, [1.0; 4]))
    }

    fn get_text_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        Some(crate::normalize_state_color(world.get::<UiText>(entity)?.color, [1.0; 4]))
    }

    fn get_image_fill(&self, world: &World, entity: Entity) -> Option<ScriptImageFillState> {
        let image = world.get::<UiImage>(entity)?;
        Some(ScriptImageFillState { draw_mode: image.draw_mode, fill: image.fill.normalized() })
    }

    fn apply_image_fill(&self, world: &mut World, entity: Entity, patch: ScriptImageFillPatch) -> Option<bool> {
        let image = world.get::<UiImage>(entity)?;
        let before = ScriptImageFillState { draw_mode: image.draw_mode, fill: image.fill };
        let next = patch.apply(before);
        if next == before && next.fill.amount.to_bits() == before.fill.amount.to_bits() { return Some(false); }
        let mut image = world.get_mut::<UiImage>(entity)?;
        image.draw_mode = next.draw_mode;
        image.fill = next.fill;
        Some(true)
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

    fn get_sorting_group(&self, world: &World, entity: Entity) -> Option<me_script::SortingGroupState> {
        let group = world.get::<me_render::SortingGroup>(entity)?;
        Some(me_script::SortingGroupState { enabled: group.enabled, sorting_layer: group.sorting_layer.clone(), order_in_layer: group.order_in_layer, sort_at_root: group.sort_at_root })
    }

    fn apply_sorting_group(&self, world: &mut World, entity: Entity, write: me_script::SortingGroupWrite) -> Option<bool> {
        use me_script::SortingGroupWrite;
        let mut group = world.get_mut::<me_render::SortingGroup>(entity)?;
        match write {
            SortingGroupWrite::Enabled(value) if group.enabled != value => group.enabled = value,
            SortingGroupWrite::Layer(value) if group.sorting_layer != value => group.sorting_layer = value,
            SortingGroupWrite::Order(value) if group.order_in_layer != value => group.order_in_layer = value,
            SortingGroupWrite::SortAtRoot(value) if group.sort_at_root != value => group.sort_at_root = value,
            _ => return Some(false),
        }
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

    fn snapshot_may_have_body_mass_properties_2d(&self, world: &World) -> bool {
        world.get_resource::<PhysicsWorld2D>().is_some_and(PhysicsWorld2D::has_published_body_mass_properties)
    }

    fn get_body_mass_properties_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptBodyMassProperties2D> {
        world.get_entity(entity).ok()?;
        let properties = world.get_resource::<PhysicsWorld2D>()?.body_mass_properties(entity)?;
        Some(me_script::ScriptBodyMassProperties2D { mass: properties.mass, local_center_of_mass: properties.local_center_of_mass.to_array(),
            world_center_of_mass: properties.world_center_of_mass.to_array(), inertia: properties.inertia })
    }

    fn get_body_point_velocity_2d(&self, world: &World, entity: Entity, point: [f32; 2], local: bool) -> Option<[f32; 2]> {
        world.get_entity(entity).ok()?;
        let physics = world.get_resource::<PhysicsWorld2D>()?;
        Some(physics.body_point_velocity(entity, Vec2::from_array(point), local)?.to_array())
    }

    fn get_fixed_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptFixedJoint2D> {
        let joint = world.get::<FixedJoint2D>(entity)?;
        Some(ScriptFixedJoint2D {
            enabled: joint.enabled,
            connected_entity: live_joint_body(world, joint.connected_body),
            collide_connected: joint.collide_connected,
            auto_configure: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a,
            local_anchor_b: joint.local_anchor_b,
            reference_angle_deg: joint.reference_angle_deg,
            is_active: world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.fixed_joint_handle(entity).is_some()),
        })
    }

    fn get_hinge_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptHingeJoint2D> {
        let joint = world.get::<HingeJoint2D>(entity)?;
        let physics = world.get_resource::<PhysicsWorld2D>();
        Some(ScriptHingeJoint2D {
            joint: ScriptFixedJoint2D {
                enabled: joint.enabled,
                connected_entity: live_joint_body(world, joint.connected_body),
                collide_connected: joint.collide_connected,
                auto_configure: joint.auto_configure_connected_anchor,
                local_anchor_a: joint.local_anchor_a,
                local_anchor_b: joint.local_anchor_b,
                reference_angle_deg: joint.reference_angle_deg,
                is_active: physics.is_some_and(|physics| physics.hinge_joint_handle(entity).is_some()),
            },
            use_limits: joint.use_limits,
            min_angle_deg: joint.limits.min_angle_deg,
            max_angle_deg: joint.limits.max_angle_deg,
            use_motor: joint.use_motor,
            motor_speed_deg: joint.motor.target_speed_deg,
            max_torque: joint.motor.max_torque,
            current_angle_deg: physics.and_then(|physics| physics.hinge_angle_deg(entity)),
            current_speed_deg: physics.and_then(|physics| physics.hinge_angular_speed_deg(entity)),
        })
    }

    fn get_fixed_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptFixedJoint3D> { joints_3d::fixed(world, entity) }

    fn get_hinge_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptHingeJoint3D> { joints_3d::hinge(world, entity) }

    fn prepare_physics_3d(&self, world: &mut World) { crate::joint_bindings::sync_runtime_3d(world); }

    fn box_cast_2d(&self, world: &World, query: me_script::ScriptBoxCastQuery2D) -> Option<me_script::ScriptBoxCastHit2D> {
        physics_2d_queries::box_cast(world, query)
    }

    fn get_contacts_2d(&self, world: &World, entity: Entity, query: me_script::ScriptContactQuery2D) -> Vec<me_script::ScriptContactPoint2D> {
        physics_2d_queries::contacts(world, entity, query)
    }

    fn overlap_capsule_2d(&self, world: &World, query: me_script::ScriptCapsuleOverlapQuery2D) -> Vec<me_script::ScriptCapsuleOverlapHit2D> {
        physics_2d_queries::overlap_capsule(world, query)
    }

    fn capsule_cast_2d(&self, world: &World, query: me_script::ScriptCapsuleCastQuery2D) -> Option<me_script::ScriptCapsuleCastHit2D> {
        physics_2d_queries::capsule_cast(world, query)
    }

    fn collider_distance_ref_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptColliderDistanceRef2D> {
        physics_2d_queries::collider_distance_ref(world, entity)
    }

    fn collider_distance_2d(&self, world: &World, a: &me_script::ScriptColliderDistanceRef2D, b: &me_script::ScriptColliderDistanceRef2D) -> me_script::ScriptColliderDistance2D {
        physics_2d_queries::collider_distance(world, a, b)
    }

    fn overlap_point_2d(&self, world: &World, query: me_script::ScriptOverlapPointQuery2D) -> Vec<Entity> {
        physics_2d_queries::overlap_point(world, query)
    }

    fn raycast_3d(&self, world: &World, query: me_script::ScriptRayQuery3D) -> Option<me_script::ScriptRayHit3D> { physics_3d::raycast(world, query) }

    fn shape_cast_3d(&self, world: &World, query: me_script::ScriptShapeQuery3D, direction: [f32; 3], max_distance: f32) -> Option<me_script::ScriptShapeCastHit3D> {
        physics_3d::shape_cast(world, query, direction, max_distance)
    }

    fn overlap_shape_3d(&self, world: &World, query: me_script::ScriptShapeQuery3D) -> Vec<me_script::ScriptOverlapHit3D> { physics_3d::overlap_shape(world, query) }

    fn has_character_controller_3d(&self, world: &World, entity: Entity) -> bool { has_script_component(world, entity, me_script::ScriptComponentType::CharacterController3D) }

    fn has_native_component(&self, world: &World, entity: Entity, component: me_script::ScriptComponentType) -> bool { has_script_component(world, entity, component) }

    fn get_character_movement_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptCharacterMovement3D> { physics_3d::character_movement(world, entity) }

    fn get_collision_mask_3d(&self, world: &World, entity: Entity) -> Option<u32> { physics_3d::mask(world, entity) }

    fn physics_events_3d(&self, world: &World, cursor: &mut me_script::ScriptPhysicsEventCursor3D) -> Vec<me_script::ScriptPhysicsEvent3D> {
        physics_3d::events(world, cursor)
    }

    fn one_way_support_2d(&self, world: &World, entity: Entity) -> ScriptOneWaySupport2D {
        physics_2d_queries::one_way_support(world, entity)
    }

    fn trigger_enters_2d(&self, world: &World, cursor: &mut usize) -> Vec<(Entity, Entity)> {
        let Some(events) = world.get_resource::<PhysicsEvents2D>() else { return Vec::new(); };
        let start = (*cursor).min(events.triggers.len());
        *cursor = events.triggers.len();
        events.triggers[start..].iter().filter(|event| event.kind == PhysicsEventKind::Enter).map(|event| (event.sensor, event.other)).collect()
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        runtime_commands::apply(world, entity, command);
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
                        sprite_path: option.sprite_path, sprite_slice_id: option.sprite_slice_id, localization_key: String::new(),
                    }).collect();
                    dropdown.value = dropdown.effective_value();
                }
                return Vec::new();
            }
        };
        vec![CanvasValueChange { entity, value }]
    }
}

pub(super) fn live_joint_body(world: &World, binding: RuntimeBodyBinding) -> Option<Entity> {
    let RuntimeBodyBinding::Entity { entity, stable_id } = binding else { return None; };
    (world.get_entity(entity).is_ok() && record_id(world, entity) == stable_id).then_some(entity)
}
