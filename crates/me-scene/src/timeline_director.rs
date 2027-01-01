//! Runtime multi-track `TimelineDirector` component, serialization, evaluation, and plugin.

use crate::animation_2d::AnimationValue2D;
use crate::animation_2d::RuntimeAnimationTarget2D;
use crate::{SceneActive, SceneName};
use bevy_ecs::prelude::*;
use me_anim::anim2d::{GenericProperty, GenericValueKind};
use me_anim::{
    AnimatorStateMachine, TimelineAsset, TimelineBinding, TimelineTrackKind, TimelineWrapMode,
};
use me_app::{App, Plugin, Stage, Time};
use me_base::AssetGuid;
use me_ecs::{LocalTransform, ParentEntity, World};
use me_render::Camera3D;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Serialized representation of [`TimelineDirector`] stored in `EntityRecord`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedTimelineDirector {
    pub asset_guid: Option<AssetGuid>,
    pub asset_path: String,
    pub play_on_awake: bool,
    pub speed: f32,
    pub wrap_mode_override: Option<TimelineWrapMode>,
    pub bindings: Vec<(u32, u64)>,
}

impl Default for SerializedTimelineDirector {
    fn default() -> Self {
        Self {
            asset_guid: None,
            asset_path: String::new(),
            play_on_awake: false,
            speed: 1.0,
            wrap_mode_override: None,
            bindings: Vec::new(),
        }
    }
}

impl SerializedTimelineDirector {
    /// Resolves serialized `(slot, stable_id)` bindings into runtime entity targets.
    pub fn resolve(&self, mut lookup: impl FnMut(u64) -> Option<Entity>) -> TimelineDirector {
        let mut bindings = BTreeMap::new();
        for &(slot, stable_id) in &self.bindings {
            if slot == 0 {
                continue;
            }
            let target = lookup(stable_id)
                .map(|entity| RuntimeAnimationTarget2D::Entity { entity, stable_id })
                .unwrap_or(RuntimeAnimationTarget2D::Missing(stable_id));
            bindings.insert(slot, target);
        }
        TimelineDirector {
            asset_guid: self.asset_guid,
            asset_path: self.asset_path.clone(),
            play_on_awake: self.play_on_awake,
            playing: false,
            time: 0.0,
            speed: self.speed,
            wrap_mode_override: self.wrap_mode_override,
            bindings,
            loaded_asset: None,
            last_fired_events: Vec::new(),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.speed.is_finite() && self.speed >= 0.0 && self.bindings.iter().all(|(slot, _)| *slot != 0)
    }
}

/// Runtime ECS component that evaluates a multi-track [`TimelineAsset`] against scene targets.
#[derive(Component, Clone, Debug)]
pub struct TimelineDirector {
    pub asset_guid: Option<AssetGuid>,
    pub asset_path: String,
    pub play_on_awake: bool,
    pub playing: bool,
    pub time: f32,
    pub speed: f32,
    pub wrap_mode_override: Option<TimelineWrapMode>,
    pub bindings: BTreeMap<u32, RuntimeAnimationTarget2D>,
    pub loaded_asset: Option<Arc<TimelineAsset>>,
    pub last_fired_events: Vec<(u32, String, String)>,
}

impl Default for TimelineDirector {
    fn default() -> Self {
        SerializedTimelineDirector::default().resolve(|_| None)
    }
}

impl TimelineDirector {
    /// Captures the authored fields for serialization using `target_id` to map entities to stable IDs.
    pub fn serialize_with(&self, mut target_id: impl FnMut(Entity) -> Option<u64>) -> SerializedTimelineDirector {
        let mut bindings = Vec::with_capacity(self.bindings.len());
        for (&slot, target) in &self.bindings {
            let stable_id = match *target {
                RuntimeAnimationTarget2D::Entity { entity, stable_id } => target_id(entity).unwrap_or(stable_id),
                RuntimeAnimationTarget2D::Missing(stable_id) => stable_id,
            };
            bindings.push((slot, stable_id));
        }
        SerializedTimelineDirector {
            asset_guid: self.asset_guid,
            asset_path: self.asset_path.clone(),
            play_on_awake: self.play_on_awake,
            speed: self.speed,
            wrap_mode_override: self.wrap_mode_override,
            bindings,
        }
    }

    /// Binds a slot ID to a generation-safe runtime target entity.
    pub fn set_binding(&mut self, slot: u32, target: Option<RuntimeAnimationTarget2D>) {
        if slot == 0 {
            return;
        }
        if let Some(target) = target {
            self.bindings.insert(slot, target);
        } else {
            self.bindings.remove(&slot);
        }
    }

    pub fn play(&mut self) {
        self.playing = true;
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    pub fn set_time(&mut self, seconds: f32) {
        if seconds.is_finite() && seconds >= 0.0 {
            self.time = seconds;
        }
    }
}

/// Plugin that advances active [`TimelineDirector`] components in `Stage::Animation`.
pub struct TimelineDirectorPlugin;

impl Plugin for TimelineDirectorPlugin {
    fn name(&self) -> &'static str {
        "me.scene.timeline_director"
    }

    fn build(&self, app: &mut App) {
        use bevy_ecs::schedule::IntoScheduleConfigs;
        app.world.register_component::<TimelineDirector>();
        app.world.register_component::<crate::HumanoidAvatar3D>();
        app.world.register_component::<me_anim::MorphTargets3D>();
        app.add_systems(
            Stage::Animation,
            step_timeline_directors_system.after(me_anim::update_animators_system),
        );
    }
}

/// Exclusive system that advances and evaluates every active [`TimelineDirector`].
pub fn step_timeline_directors_system(world: &mut World) {
    let dt = world.get_resource::<Time>().map_or(0.0, |t| t.delta_seconds);
    let entities: Vec<Entity> = world
        .query_filtered::<Entity, With<TimelineDirector>>()
        .iter(world)
        .collect();
    if entities.is_empty() {
        return;
    }
    let hierarchy_active: Vec<(Entity, bool)> = {
        let mut active = Vec::with_capacity(entities.len());
        for &entity in &entities {
            let is_active = is_hierarchy_active(world, entity);
            active.push((entity, is_active));
        }
        active
    };

    for (director_entity, is_active) in hierarchy_active {
        if !is_active {
            continue;
        }
        let Some((asset, prev_time, playing, speed, wrap_override, bindings)) =
            world.get::<TimelineDirector>(director_entity).map(|d| {
                (
                    d.loaded_asset.clone(),
                    d.time,
                    d.playing,
                    d.speed,
                    d.wrap_mode_override,
                    d.bindings.clone(),
                )
            })
        else {
            continue;
        };
        let Some(asset) = asset else {
            continue;
        };
        let mut fired_events = Vec::new();
        let (curr_time, finished) = if playing && dt.is_finite() && dt > 0.0 && speed.is_finite() && speed > 0.0 {
            let raw_next = prev_time + dt * speed;
            let wrap = wrap_override.unwrap_or(asset.wrap_mode);
            let dur = asset.effective_duration();
            let wrapped = wrap == TimelineWrapMode::Loop && dur > 1e-6 && raw_next >= dur;
            let (next_time, finished) = asset.wrap_time(raw_next, wrap);
            for (track_id, marker) in asset.collect_events_in_window(prev_time, next_time, wrapped) {
                fired_events.push((track_id, marker.name.clone(), marker.payload.clone()));
            }
            (next_time, finished)
        } else {
            (prev_time, false)
        };

        if let Some(mut director) = world.get_mut::<TimelineDirector>(director_entity) {
            director.time = curr_time;
            director.last_fired_events = fired_events;
            if finished {
                director.playing = false;
            }
        }
        if playing || dt == 0.0 {
            evaluate_tracks(world, director_entity, &bindings, &asset, curr_time);
        }
    }
}

/// Evaluates `asset` at `time` directly onto the targets resolved from `director_entity`,
/// without advancing playback state (useful for Editor scrubbing/preview).
pub fn evaluate_timeline_director_at(
    world: &mut World,
    director_entity: Entity,
    asset: &TimelineAsset,
    time: f32,
) {
    let clamped = if time.is_finite() { time.max(0.0) } else { 0.0 };
    let bindings = world
        .get::<TimelineDirector>(director_entity)
        .map(|d| d.bindings.clone())
        .unwrap_or_default();
    if let Some(mut director) = world.get_mut::<TimelineDirector>(director_entity) {
        director.time = clamped;
    }
    evaluate_tracks(world, director_entity, &bindings, asset, clamped);
}

fn evaluate_tracks(
    world: &mut World,
    director_entity: Entity,
    bindings: &BTreeMap<u32, RuntimeAnimationTarget2D>,
    asset: &TimelineAsset,
    time: f32,
) {
    for track in &asset.tracks {
        if track.muted {
            continue;
        }
        let Some(target) = resolve_binding(world, director_entity, bindings, &track.binding) else {
            continue;
        };
        match &track.kind {
            TimelineTrackKind::Transform { mode, translation, rotation, scale } => {
                let (t, r, s) = TimelineAsset::sample_transform(*mode, translation, rotation, scale, time);
                if (t.is_some() || r.is_some() || s.is_some())
                    && let Some(mut tr) = world.get_mut::<LocalTransform>(target)
                {
                    if let Some(t) = t {
                        tr.translation = t.to_array();
                    }
                    if let Some(r) = r {
                        tr.rotation = r.normalize().to_array();
                    }
                    if let Some(s) = s {
                        tr.scale = s.to_array();
                    }
                }
            }
            TimelineTrackKind::Property { property, mode, keys } => {
                if let Some(raw) = TimelineAsset::sample_property(*mode, keys, time) {
                    apply_property(world, target, *property, raw);
                }
            }
            TimelineTrackKind::Activation { clips } => {
                let active = TimelineAsset::is_active_at(clips, time);
                if let Some(mut current) = world.get_mut::<SceneActive>(target) {
                    if current.0 != active {
                        current.0 = active;
                    }
                } else if let Ok(mut entity_mut) = world.get_entity_mut(target) {
                    entity_mut.insert(SceneActive(active));
                }
            }
            TimelineTrackKind::Camera { clips } => {
                let active_clip = TimelineAsset::active_camera_at(clips, time);
                if let Some(mut cam) = world.get_mut::<Camera3D>(target) {
                    let is_active = active_clip.is_some();
                    if cam.active != is_active {
                        cam.active = is_active;
                    }
                    if let Some(clip) = active_clip
                        && let Some(fov) = clip.fov_degrees
                        && fov.is_finite()
                    {
                        cam.fov_y_degrees = fov.clamp(1.0, 179.0);
                    }
                }
            }
            TimelineTrackKind::AnimationClip { clips } => {
                if let Some(clip) = clips.iter().find(|c| time >= c.start && time < c.start + c.duration)
                    && let Some(mut animator) = world.get_mut::<AnimatorStateMachine>(target)
                    && animator.clips.contains_key(&clip.clip_name)
                {
                    let local_t = (time - clip.start) * clip.speed;
                    animator.configure_playback(&clip.clip_name, true, clip.looping, clip.speed, local_t);
                }
            }
            TimelineTrackKind::Audio { .. } | TimelineTrackKind::Event { .. } => {}
        }
    }
}

fn apply_property(world: &mut World, target: Entity, property: GenericProperty, raw: [f32; 3]) {
    let value = match property.value_kind() {
        GenericValueKind::Scalar => AnimationValue2D::Scalar(raw[0]),
        GenericValueKind::Vec2 => AnimationValue2D::Vec2([raw[0], raw[1]]),
        GenericValueKind::Vec3 => AnimationValue2D::Vec3(raw),
    };
    crate::animation_2d::property_generic::write(world, target, property, &value);
}

fn resolve_binding(
    world: &mut World,
    director_entity: Entity,
    bindings: &BTreeMap<u32, RuntimeAnimationTarget2D>,
    binding: &TimelineBinding,
) -> Option<Entity> {
    match binding {
        TimelineBinding::SelfRoot => world.get_entity(director_entity).ok().map(|_| director_entity),
        TimelineBinding::Slot(id) => bindings.get(id).and_then(|target| match *target {
            RuntimeAnimationTarget2D::Entity { entity, .. } => world.get_entity(entity).ok().map(|_| entity),
            RuntimeAnimationTarget2D::Missing(_) => None,
        }),
        TimelineBinding::RelativePath(path) => resolve_relative_path(world, director_entity, path),
    }
}

fn resolve_relative_path(world: &mut World, root: Entity, path: &str) -> Option<Entity> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Some(root);
    }
    let mut current = root;
    for segment in trimmed.split('/').filter(|s| !s.is_empty() && *s != ".") {
        let mut found = None;
        for (entity, parent, name) in world.query::<(Entity, &ParentEntity, &SceneName)>().iter(world) {
            if parent.0 == current && name.0 == segment {
                found = Some(entity);
                break;
            }
        }
        current = found?;
    }
    Some(current)
}

fn is_hierarchy_active(world: &World, mut entity: Entity) -> bool {
    let mut hops = 0usize;
    while hops < 1024 {
        if world.get::<SceneActive>(entity).is_some_and(|a| !a.0) {
            return false;
        }
        let Some(parent) = world.get::<ParentEntity>(entity).map(|p| p.0) else {
            return true;
        };
        if parent == entity {
            return true;
        }
        entity = parent;
        hops += 1;
    }
    true
}
