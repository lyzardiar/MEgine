//! Authored scene access shared by the Editor and Player script sessions.

use crate::{DropdownOption, SceneName, UiCanvas, UiDropdown, UiImage, UiSlider, UiText, UiToggle, animation_2d::AnimationRuntime2D, normalize_dropdown_value, normalize_slider, record_keys::record_id};
use me_base::Vec2;
#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
use me_audio::AudioEngine;
#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
use me_audio::{AudioSource, MixerGroupId, MixerGroupRef};
#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
use me_base::AssetGuid;
use me_ecs::{Entity, SceneRecordId, World, bevy_ecs::world::EntityRef};
#[cfg(test)]
use me_physics::{FixedJoint2D, HingeJoint2D};
use me_physics::{PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding};
use me_render::SpriteRenderer;
use me_script::localization_api::{BindingWrite, Param};
use me_script::{ScriptFixedRect, CanvasControlCommand, CanvasControlValue, CanvasValueChange, ScriptBodyMotion2D, ScriptHostAdapter, ScriptImageFillPatch, ScriptImageFillState, ScriptOneWaySupport2D, ScriptRuntimeCommand};
#[cfg(any(not(target_arch = "wasm32"), feature = "audio"))]
use me_script::{ScriptAudioCommand, ScriptAudioGroup};
#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
use me_script::{ScriptVoice, ScriptVoiceState};

#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
mod audio_dsp;
#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
mod audio_voice;
#[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
mod native_audio;
mod drag_drop;
mod entity_edits;
mod physics_2d_queries;
mod physics_3d;
mod joints_3d;
mod joints_extended;
mod ragdoll_3d;
mod quality;
mod native_components;
pub use native_components::has_script_component;
mod runtime_commands;
mod snapshot_access;
mod ui_components;
mod virtual_list;
mod wave12;
mod wave13;
#[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
mod runtime_entities;
#[cfg(test)]
mod tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod joints_2d_write_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod joints_v107_tests;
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

/// Entities whose `ReflectionProbe3D` received a script request to re-render.
#[derive(me_ecs::Resource, Default, Debug)]
pub struct PendingReflectionProbeRenders(pub Vec<Entity>);

impl PendingReflectionProbeRenders {
    pub fn take(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.0)
    }
}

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
    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_quality(&self, world: &mut World, project: &std::path::Path) { quality::prepare(world, project); }
    #[cfg(not(target_arch = "wasm32"))]
    fn apply_quality_level(&self, world: &mut World, settings: &me_project::quality_settings::ProjectQualitySettings) { quality::apply_level(world, settings); }
    #[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
    fn prepare_prefab_spawn(&self, world: &World, path: &str, parent: Option<Entity>, offset: [f32; 3], caller: Option<Entity>) -> Result<me_script::PreparedScriptPrefab, String> {
        runtime_entities::prepare_spawn(world, path, parent, offset, caller)
    }
    fn is_runtime_scene_entity(&self, world: &World, entity: Entity) -> bool { crate::format::authored_scene_entity(world, entity) }
    #[cfg(not(target_arch = "wasm32"))]
    fn supports_runtime_entity_edits(&self) -> bool { true }
    #[cfg(not(target_arch = "wasm32"))]
    fn runtime_scene_owner(&self, world: &World, entity: Option<Entity>) -> Option<u64> { entity_edits::owner(world, entity) }
    #[cfg(not(target_arch = "wasm32"))]
    fn runtime_entity_tag<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { world.get::<crate::SceneTag>(entity).map(|tag| tag.0.as_str()) }
    #[cfg(not(target_arch = "wasm32"))]
    fn create_runtime_entity(&self, world: &mut World, owner: Option<u64>, parent: Option<Entity>, options: me_script::ScriptEntityCreate) -> Result<Entity, String> {
        entity_edits::create(world, owner, parent, options)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn clone_runtime_entity(&self, world: &mut World, owner: Option<u64>, source: Entity, parent: Option<Entity>, name: Option<String>) -> Result<Entity, String> {
        entity_edits::clone_subtree(world, owner, source, parent, name)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn validate_runtime_reparent(&self, world: &World, target: Entity, parent: Option<Entity>) -> Result<(), &'static str> { entity_edits::validate_reparent(world, target, parent) }
    #[cfg(not(target_arch = "wasm32"))]
    fn reparent_runtime_entity(&self, world: &mut World, target: Entity, parent: Option<Entity>) -> Result<bool, String> { entity_edits::reparent(world, target, parent) }
    fn supports_runtime_component(&self, component: me_script::ScriptRuntimeComponent) -> bool { entity_edits::supports_component(component) }
    fn has_runtime_component(&self, world: &World, target: Entity, component: me_script::ScriptRuntimeComponent) -> bool { entity_edits::has_component(world, target, component) }
    #[cfg(not(target_arch = "wasm32"))]
    fn edit_runtime_component(&self, world: &mut World, target: Entity, component: me_script::ScriptRuntimeComponent, add: bool) -> Result<(), String> {
        entity_edits::edit_component(world, target, component, add)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn remove_runtime_entities(&self, world: &mut World, entities: &std::collections::HashSet<Entity>) { crate::scene_switch::resources::remove_scene(world, entities); }
    #[cfg(not(target_arch = "wasm32"))]
    fn runtime_structure_changed(&self, world: &mut World) {
        crate::hierarchy::update_hierarchy_order(world);
        crate::scene_switch::resources::synchronize(world);
        me_script::ScriptCanvasLayoutSource::invalidate(world);
        me_script::ScriptCanvasCoordinates::invalidate(world);
    }
    fn snapshot_access(&self, world: &World, archetype: &bevy_ecs::archetype::Archetype) -> me_script::ScriptSnapshotAccess { snapshot_access::fields(world, archetype) }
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
    fn entity_deactivated(&self, world: &mut World, entity: Entity) { Self::invalidate_deactivated_particle_targets(world, entity); }
    fn is_canvas(&self, world: &World, entity: Entity) -> bool { world.get::<UiCanvas>(entity).is_some() }
    #[cfg(feature = "navigation")]
    fn navigation_mesh(&self, world: &World) -> Option<std::sync::Arc<me_nav::NavMesh3D>> { crate::navigation::registry::published_navigation(world).mesh }
    #[cfg(feature = "navigation")]
    fn navigation_links(&self, world: &World) -> std::sync::Arc<[me_nav::NavLinkEdge3D]> { crate::navigation::registry::published_navigation(world).edges }
    #[cfg(feature = "navigation")]
    fn navigation_meshes(&self, world: &World) -> std::collections::BTreeMap<u32, std::sync::Arc<me_nav::NavMesh3D>> {
        crate::navigation::registry::published_navigation(world).slots.into_iter().filter_map(|(id, slot)| Some((id, slot.mesh?))).collect()
    }
    #[cfg(feature = "navigation")]
    fn navigation_links_by_type(&self, world: &World) -> std::collections::BTreeMap<u32, std::sync::Arc<[me_nav::NavLinkEdge3D]>> {
        crate::navigation::registry::published_navigation(world).slots.into_iter().filter(|(_, slot)| !slot.edges.is_empty()).map(|(id, slot)| (id, slot.edges)).collect()
    }
    #[cfg(feature = "navigation")]
    fn navigation_agent(&self, world: &World, entity: Entity) -> Option<me_script::ScriptAgentStatus3D> {
        let agent = world.get::<crate::NavAgent3D>(entity)?;
        let runtime = world.get::<crate::NavAgentRuntime3D>(entity);
        let avoidance = crate::nav_agent_avoidance_3d(world, entity)?;
        let mut status = me_script::ScriptAgentStatus3D { enabled: agent.enabled, state: crate::AgentState::Stopped, path_status: None,
            has_path: false, velocity: [0.0; 3], speed: 0.0, remaining_distance: 0.0, destination: None, waypoint_count: 0,
            current_waypoint_index: 0, avoidance, agent_type_id: agent.agent_type_id };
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
    #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
    fn navigation_agent_area_filter(&self, world: &World, entity: Entity) -> Option<me_nav::NavAreaFilter3D> { crate::nav_agent_area_filter_3d(world, entity) }
    fn prepare_navigation_3d(&self, world: &mut World, project: &std::path::Path, editor: bool) { crate::navigation::begin_navigation_play(world, project, editor); }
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
    fn audio_group_effect(&self, world: &World, id: AssetGuid, effect: me_project::audio_mixer::MixerInsert) -> Option<me_script::ScriptMixerEffect> {
        audio_dsp::get(world.get_non_send::<AudioEngine>()?, MixerGroupId(id), effect)
    }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn resolve_audio_snapshot(&self, world: &World, key: &str) -> Option<AssetGuid> { Some(world.get_non_send::<AudioEngine>()?.mixer_snapshot(key)?.0.0) }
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
    fn audio_group_state(&self, world: &World, id: AssetGuid) -> Option<(f32, bool)> { world.get_resource::<crate::WebMixer>()?.group_state(MixerGroupId(id)) }
    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn resolve_audio_snapshot(&self, world: &World, key: &str) -> Option<AssetGuid> { Some(world.get_resource::<crate::WebMixer>()?.resolve_snapshot(key)?.0) }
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
    fn can_stage_web_one_shot_2d(&self, world: &World, entity: Entity, staged: usize) -> bool { crate::web_audio::can_stage(world, entity, staged) }
    #[cfg(target_arch = "wasm32")]
    fn apply_web_one_shot_2d(&self, world: &mut World, entity: Entity, volume_scale: f32) { crate::web_audio::enqueue(world, entity, volume_scale); }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn audio_clip_duration_2d(&self, world: &World, entity: Entity) -> Option<f64> { audio_voice::clip_duration_2d(world, entity) }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn can_play_audio_voice_3d(&self, world: &World, entity: Entity) -> bool { audio_voice::can_play_3d(world, entity) }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn audio_voice_state(&self, world: &World, key: &ScriptVoice) -> ScriptVoiceState { audio_voice::state(world, key) }
    #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio"))]
    fn audio_voice_position_seconds(&self, world: &World, key: &ScriptVoice) -> Option<f64> { audio_voice::position_seconds(world, key) }
    #[cfg(all(target_arch = "wasm32", feature = "audio"))]
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, group) = command { set_source_output_group(world, entity, group); return; }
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
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) { native_audio::apply(world, command); }
    fn snapshot_entity_name<'w>(&self, _world: &'w World, row: EntityRef<'w>) -> Option<&'w str> { row.get::<SceneName>().map(|name| name.0.as_str()) }
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { world.get::<SceneName>(entity).map(|name| name.0.as_str()) }
    fn get_anchored_position(&self, world: &World, entity: Entity) -> Option<[f32; 2]> { Some(world.get::<crate::RectTransform>(entity)?.anchored_position) }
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
        if rect.anchor_min != rect.anchor_max || (rect.size_delta == [width, height] && rect.pivot == [x, y]) { return false; }
        rect.size_delta = [width, height];
        rect.pivot = [x, y];
        true
    }
    fn get_rect_rotation(&self, world: &World, entity: Entity) -> Option<f32> { Some(world.get::<crate::RectTransform>(entity)?.rotation_degrees) }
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
    fn snapshot_entity_stable_id(&self, _world: &World, row: EntityRef<'_>) -> Option<u64> { Some(row.get::<SceneRecordId>().map_or_else(|| row.id().to_bits(), |id| id.0)) }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> { world.get_entity(entity).ok().map(|_| record_id(world, entity)) }
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { world.get::<UiText>(entity).map(|text| text.text.as_str()) }
    fn get_sprite_order(&self, world: &World, entity: Entity) -> Option<i32> { world.get::<SpriteRenderer>(entity).map(|sprite| sprite.order_in_layer) }
    fn get_sprite_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> { world.get::<SpriteRenderer>(entity).map(|sprite| sprite.color) }
    fn supports_localization(&self, world: &World, entity: Entity) -> bool { world.get::<UiText>(entity).is_some() }
    fn localization_enabled(&self, world: &World, entity: Entity) -> bool { world.get::<crate::LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled) }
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
    fn set_sprite_order(&self, world: &mut World, entity: Entity, order: i32) { if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.order_in_layer = order; } }
    fn set_sprite_color(&self, world: &mut World, entity: Entity, rgba: [f32; 4]) { if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.color = rgba; } }
    fn get_button_interactable(&self, world: &World, entity: Entity) -> Option<bool> { Some(world.get::<crate::UiButton>(entity)?.interactable) }
    fn get_mesh_renderer_enabled(&self, world: &World, entity: Entity) -> Option<bool> { Some(world.get::<me_render::MeshRenderer>(entity)?.enabled) }
    fn get_material_base_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> { runtime_commands::get_material_base_color(world, entity) }
    fn get_image_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> { Some(crate::normalize_state_color(world.get::<UiImage>(entity)?.color, [1.0; 4])) }
    fn get_text_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> { Some(crate::normalize_state_color(world.get::<UiText>(entity)?.color, [1.0; 4])) }
    fn get_ui_snapshot(&self, world: &World, entity: Entity) -> Option<me_script::ScriptUiSnapshot> { ui_components::get_ui_snapshot(world, entity) }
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
    fn snapshot_may_have_body_mass_properties_2d(&self, world: &World) -> bool { world.get_resource::<PhysicsWorld2D>().is_some_and(PhysicsWorld2D::has_published_body_mass_properties) }
    fn get_body_mass_properties_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptBodyMassProperties2D> {
        world.get_entity(entity).ok()?;
        let properties = world.get_resource::<PhysicsWorld2D>()?.body_mass_properties(entity)?;
        Some(me_script::ScriptBodyMassProperties2D { mass: properties.mass, local_center_of_mass: properties.local_center_of_mass.to_array(),
            world_center_of_mass: properties.world_center_of_mass.to_array(), inertia: properties.inertia })
    }
    fn get_body_point_velocity_2d(&self, world: &World, entity: Entity, point: [f32; 2], local: bool) -> Option<[f32; 2]> {
        world.get_entity(entity).ok()?;
        Some(world.get_resource::<PhysicsWorld2D>()?.body_point_velocity(entity, Vec2::from_array(point), local)?.to_array())
    }
    fn get_fixed_joint_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptFixedJoint2D> { joints_extended::fixed_2d(world, entity) }
    fn get_hinge_joint_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptHingeJoint2D> { joints_extended::hinge_2d(world, entity) }
    fn get_distance_joint_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptDistanceJoint2D> { joints_extended::distance_2d(world, entity) }
    fn get_spring_joint_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptSpringJoint2D> { joints_extended::spring_2d(world, entity) }
    fn get_prismatic_joint_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptPrismaticJoint2D> { joints_extended::prismatic_2d(world, entity) }
    fn get_fixed_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptFixedJoint3D> { joints_3d::fixed(world, entity) }
    fn get_hinge_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptHingeJoint3D> { joints_3d::hinge(world, entity) }
    fn get_distance_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptDistanceJoint3D> { joints_extended::distance_3d(world, entity) }
    fn get_spring_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptSpringJoint3D> { joints_extended::spring_3d(world, entity) }
    fn get_prismatic_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptPrismaticJoint3D> { joints_extended::prismatic_3d(world, entity) }
    fn get_configurable_joint_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptConfigurableJoint3D> { joints_extended::configurable_3d(world, entity) }
    fn get_animator_state_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptAnimatorState3D> { joints_extended::animator_state_3d(world, entity) }
    fn prepare_physics_3d(&self, world: &mut World) { crate::joint_bindings::sync_runtime_3d(world); }
    fn get_gravity_2d(&self, world: &World) -> Option<[f32; 2]> { world.get_resource::<me_physics::PhysicsSettings2D>().map(|settings| settings.effective_gravity().to_array()) }
    fn get_gravity_3d(&self, world: &World) -> Option<[f32; 3]> { world.get_resource::<me_physics::PhysicsSettings3D>().map(|settings| settings.effective_gravity().to_array()) }
    fn get_body_velocity_3d(&self, world: &World, entity: Entity) -> Option<[f32; 3]> { world.get_resource::<me_physics::PhysicsWorld3D>()?.body_velocity(entity).map(|velocity| velocity.to_array()) }
    fn raycast_2d(&self, world: &World, query: me_script::ScriptRayQuery2D) -> Option<me_script::ScriptRayHit2D> { physics_2d_queries::raycast(world, query) }
    fn box_cast_2d(&self, world: &World, query: me_script::ScriptBoxCastQuery2D) -> Option<me_script::ScriptBoxCastHit2D> { physics_2d_queries::box_cast(world, query) }
    fn get_contacts_2d(&self, world: &World, entity: Entity, query: me_script::ScriptContactQuery2D) -> Vec<me_script::ScriptContactPoint2D> { physics_2d_queries::contacts(world, entity, query) }
    fn overlap_capsule_2d(&self, world: &World, query: me_script::ScriptCapsuleOverlapQuery2D) -> Vec<me_script::ScriptCapsuleOverlapHit2D> { physics_2d_queries::overlap_capsule(world, query) }
    fn capsule_cast_2d(&self, world: &World, query: me_script::ScriptCapsuleCastQuery2D) -> Option<me_script::ScriptCapsuleCastHit2D> { physics_2d_queries::capsule_cast(world, query) }
    fn find_path_2d(&self, world: &World, query: me_script::ScriptNavPathQuery2D) -> me_script::ScriptNavPathResult2D { crate::tilemap_navigation::find_path_2d(world, query) }
    fn collider_distance_ref_2d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptColliderDistanceRef2D> { physics_2d_queries::collider_distance_ref(world, entity) }
    fn collider_distance_2d(&self, world: &World, a: &me_script::ScriptColliderDistanceRef2D, b: &me_script::ScriptColliderDistanceRef2D) -> me_script::ScriptColliderDistance2D { physics_2d_queries::collider_distance(world, a, b) }
    fn overlap_point_2d(&self, world: &World, query: me_script::ScriptOverlapPointQuery2D) -> Vec<Entity> { physics_2d_queries::overlap_point(world, query) }
    fn raycast_3d(&self, world: &World, query: me_script::ScriptRayQuery3D) -> Option<me_script::ScriptRayHit3D> { physics_3d::raycast(world, query) }
    fn shape_cast_3d(&self, world: &World, query: me_script::ScriptShapeQuery3D, direction: [f32; 3], max_distance: f32) -> Option<me_script::ScriptShapeCastHit3D> { physics_3d::shape_cast(world, query, direction, max_distance) }
    fn overlap_shape_3d(&self, world: &World, query: me_script::ScriptShapeQuery3D) -> Vec<me_script::ScriptOverlapHit3D> { physics_3d::overlap_shape(world, query) }
    fn has_character_controller_3d(&self, world: &World, entity: Entity) -> bool { has_script_component(world, entity, me_script::ScriptComponentType::CharacterController3D) }
    fn has_native_component(&self, world: &World, entity: Entity, component: me_script::ScriptComponentType) -> bool { has_script_component(world, entity, component) }
    fn get_character_movement_3d(&self, world: &World, entity: Entity) -> Option<me_script::ScriptCharacterMovement3D> { physics_3d::character_movement(world, entity) }
    fn get_collision_mask_3d(&self, world: &World, entity: Entity) -> Option<u32> { physics_3d::mask(world, entity) }
    fn sample_terrain_height(&self, world: &World, entity: Entity, world_x: f32, world_z: f32) -> Option<f32> {
        let terrain = world.get::<me_render::Terrain3D>(entity)?;
        if !terrain.enabled { return None; }
        let wt = world.get::<me_ecs::WorldTransform>(entity)?;
        terrain.sample_height_world(wt.to_mat4(), world_x, world_z)
    }
    fn sample_terrain_normal(&self, world: &World, entity: Entity, world_x: f32, world_z: f32) -> Option<[f32; 3]> {
        let terrain = world.get::<me_render::Terrain3D>(entity)?;
        if !terrain.enabled { return None; }
        let wt = world.get::<me_ecs::WorldTransform>(entity)?;
        terrain.sample_normal_world(wt.to_mat4(), world_x, world_z).map(|n| n.to_array())
    }
    fn set_blackboard_value(&self, world: &mut World, entity: Entity, key: &str, value: Option<me_script::ScriptBlackboardValue>) -> Result<bool, String> {
        wave12::set_blackboard_value(world, entity, key, value)
    }
    fn get_blackboard_value(&self, world: &World, entity: Entity, key: &str) -> Option<me_script::ScriptBlackboardValue> {
        wave12::get_blackboard_value(world, entity, key)
    }
    fn get_perceived_target(&self, world: &World, entity: Entity) -> Option<me_script::ScriptPerceivedTarget> {
        wave12::get_perceived_target(world, entity)
    }
    fn emit_ai_noise(&self, world: &mut World, source: Option<Entity>, position: [f32; 3], radius: f32, loudness: f32, team_id: u32) -> Result<bool, String> {
        wave12::emit_ai_noise(world, source, position, radius, loudness, team_id)
    }
    fn peek_behavior_actions(&self, world: &World, entity: Entity) -> Vec<me_script::ScriptBehaviorAction> {
        wave12::peek_behavior_actions(world, entity)
    }
    fn clear_behavior_actions(&self, world: &mut World, entity: Entity) -> Result<(), String> {
        wave12::clear_behavior_actions(world, entity)
    }
    fn set_vehicle_input(&self, world: &mut World, entity: Entity, input: me_script::ScriptVehicleInput) -> Result<bool, String> {
        wave12::set_vehicle_input(world, entity, input)
    }
    fn get_vehicle_telemetry(&self, world: &World, entity: Entity) -> Option<me_script::ScriptVehicleTelemetry> {
        wave12::get_vehicle_telemetry(world, entity)
    }
    fn set_cloth_wind(&self, world: &mut World, entity: Entity, wind: [f32; 3], turbulence: Option<f32>) -> Result<bool, String> {
        wave12::set_cloth_wind(world, entity, wind, turbulence)
    }
    fn add_soft_body_impulse(&self, world: &mut World, entity: Entity, impulse: [f32; 3]) -> Result<bool, String> {
        wave12::add_soft_body_impulse(world, entity, impulse)
    }
    fn net_host(&self, world: &mut World, port: u16) -> Result<bool, String> {
        wave13::net_host(world, port)
    }
    fn net_connect(&self, world: &mut World, addr: &str) -> Result<bool, String> {
        wave13::net_connect(world, addr)
    }
    fn net_disconnect(&self, world: &mut World) -> Result<(), String> {
        wave13::net_disconnect(world)
    }
    fn net_get_status(&self, world: &World) -> me_script::ScriptNetStatus {
        wave13::net_get_status(world)
    }
    fn net_entity_id(&self, world: &World, entity: Entity) -> Option<u64> {
        wave13::net_entity_id(world, entity)
    }
    fn net_send_rpc(&self, world: &mut World, entity: Entity, method: &str, payload: &str, target: &str) -> Result<bool, String> {
        wave13::net_send_rpc(world, entity, method, payload, target)
    }
    fn peek_net_rpcs(&self, world: &World, entity: Option<Entity>) -> Vec<me_script::ScriptNetRpc> {
        wave13::peek_net_rpcs(world, entity)
    }
    fn clear_net_rpcs(&self, world: &mut World, entity: Option<Entity>) -> Result<(), String> {
        wave13::clear_net_rpcs(world, entity)
    }
    fn net_set_prop(&self, world: &mut World, entity: Entity, key: &str, value: Option<me_script::ScriptNetPropValue>) -> Result<bool, String> {
        wave13::net_set_prop(world, entity, key, value)
    }
    fn net_get_prop(&self, world: &World, entity: Entity, key: &str) -> Option<me_script::ScriptNetPropValue> {
        wave13::net_get_prop(world, entity, key)
    }
    fn net_submit_input(&self, world: &mut World, move_axis: [f32; 3], look_yaw: f32, buttons: u32) -> Result<bool, String> {
        wave13::net_submit_input(world, move_axis, look_yaw, buttons)
    }
    fn dlc_list_mounted(&self, world: &World) -> Vec<me_script::ScriptDlcMountInfo> {
        wave13::dlc_list_mounted(world)
    }
    fn dlc_mount_pak(&self, world: &mut World, id: &str, rel_path: &str, expected_blake3: Option<&str>, priority: i32) -> Result<bool, String> {
        wave13::dlc_mount_pak(world, id, rel_path, expected_blake3, priority)
    }
    fn dlc_unmount(&self, world: &mut World, id: &str) -> Result<bool, String> {
        wave13::dlc_unmount(world, id)
    }
    fn dlc_read_text(&self, world: &World, virtual_path: &str) -> Option<String> {
        wave13::dlc_read_text(world, virtual_path)
    }
    fn physics_events_3d(&self, world: &World, cursor: &mut me_script::ScriptPhysicsEventCursor3D) -> Vec<me_script::ScriptPhysicsEvent3D> { physics_3d::events(world, cursor) }
    fn one_way_support_2d(&self, world: &World, entity: Entity) -> ScriptOneWaySupport2D { physics_2d_queries::one_way_support(world, entity) }
    fn trigger_enters_2d(&self, world: &World, cursor: &mut usize) -> Vec<(Entity, Entity)> {
        let Some(events) = world.get_resource::<PhysicsEvents2D>() else { return Vec::new(); };
        let triggers = &events.triggers[(*cursor).min(events.triggers.len())..];
        *cursor = events.triggers.len();
        triggers.iter().filter(|event| event.kind == PhysicsEventKind::Enter).map(|event| (event.sensor, event.other)).collect()
    }
    fn physics_events_2d(&self, world: &World, cursor: &mut me_script::ScriptPhysicsEventCursor2D) -> Vec<me_script::ScriptPhysicsEvent2D> { physics_2d_queries::events(world, cursor) }
    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) { runtime_commands::apply(world, entity, command); }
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
