//! Synchronize the selected editor emitter and expose its last completed Scene draw.

use super::{SessionSeeds, Target, input};
use crate::state::{ActiveModal, EditorState, FocusPanel};
use me_app::{App, Time};
use me_base::Mat4;
use me_ecs::{Entity, HierarchyOrder, SceneRecordId, WorldTransform};
#[cfg(test)]
use me_render::particle_2d_assets::{ParticleSpriteState, append_particle_quads};
#[cfg(test)]
use me_render::particle_2d_frame::ParticleDrawFrame2D;
use me_render::{World2dDrawKind, World2dOrder, world_sort_key};
use me_scene::SceneName;
use me_physics::ParticleQuerySnapshot2D;
use me_vfx::{EmitterInput2D, ParticleDiagnostic2D, ParticleQuad2D, ParticleSimulation2D, ParticleSystem2D};
use std::borrow::Cow;
use std::time::Instant;

// Preview keys belong to the snapshot and survive the ECS remap on Stop.
pub(super) const EMITTER: u64 = 0;

pub(super) struct Reference<'a> {
    record_id: u64,
    pub(super) entity: Option<Entity>,
    config: Option<Cow<'a, ParticleSystem2D>>,
    pose: Option<[u32; 16]>,
    order: u32,
    active: bool,
}

impl PartialEq for Reference<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.record_id == other.record_id && self.entity == other.entity && self.pose == other.pose && self.order == other.order
            && self.active == other.active && (self.config == other.config || self.config.as_deref().zip(other.config.as_deref()).is_some_and(|(left, right)| {
                // A malformed target with NaN settings must not continuously invalidate the parent's frame.
                (left.validate().is_err() || right.validate().is_err()) && ron::to_string(left).is_ok_and(|left| ron::to_string(right).is_ok_and(|right| left == right))
            }))
    }
}

impl Reference<'_> {
    fn into_owned(self) -> Reference<'static> {
        Reference { config: self.config.map(|config| Cow::Owned(config.into_owned())), ..self }
    }

    fn input(&self, index: usize, parent: Entity) -> Option<(Entity, EmitterInput2D<'_>)> {
        let entity = self.entity.filter(|&entity| entity != parent)?;
        let config = self.config.as_deref().filter(|config| config.trigger_only)?;
        let world_transform = Mat4::from_cols_array(&self.pose?.map(f32::from_bits));
        Some((entity, EmitterInput2D { key: index as u64 + 1, hierarchy_order: self.order, hierarchy_active: self.active, config, world_transform }))
    }

    pub(super) fn awake_config(&self, parent: Entity) -> Option<&ParticleSystem2D> {
        self.entity.filter(|&entity| entity != parent)?;
        self.config.as_deref().filter(|config| self.pose.is_some() && self.active && config.enabled && config.trigger_only && config.play_on_awake)
    }
}

fn references<'a>(app: &'a App, config: &ParticleSystem2D) -> Vec<Reference<'a>> {
    let slots = config.sub_emitters;
    if config.trigger_only || slots.is_empty() { return Vec::new(); }
    let mut query = app.world.try_query::<(Entity, &SceneRecordId)>();
    let mut result: Vec<Reference<'_>> = Vec::new();
    for slot in [slots.on_collision, slots.on_lifetime_end].into_iter().flatten() {
        let record_id = slot.target.record_id();
        if result.iter().any(|reference| reference.record_id == record_id) { continue; }
        let entity = query.as_mut().and_then(|query| {
            let mut found = query.iter(&app.world).filter(|(_, id)| id.0 == record_id);
            let (entity, _) = found.next()?;
            found.next().is_none().then_some(entity)
        });
        let config = entity.and_then(|entity| app.world.get::<ParticleSystem2D>(entity)).map(Cow::Borrowed);
        let pose = entity.and_then(|entity| app.world.get::<WorldTransform>(entity)).map(|pose| pose.matrix.map(f32::to_bits));
        let order = entity.and_then(|entity| app.world.get::<HierarchyOrder>(entity)).map_or(u32::MAX, |order| order.0);
        let active = entity.is_some_and(|entity| EditorState::is_entity_active(app, entity));
        result.push(Reference { record_id, entity, config, pose, order, active });
    }
    result
}

fn input<'a>(target: &Target, config: &'a ParticleSystem2D) -> EmitterInput2D<'a> {
    EmitterInput2D { key: EMITTER, hierarchy_order: target.order, hierarchy_active: target.active, config, world_transform: target.pose }
}

fn validate(target: &Target) -> Option<String> {
    if let Err(error) = target.config.validate() { return Some(format!("Invalid particle settings · {error}")); }
    if !target.config.enabled { return Some("Particle System 2D is disabled.".into()); }
    if !target.active { return Some("Emitter is inactive in the Hierarchy.".into()); }
    if !target.has_pose { return Some("Emitter has no world transform.".into()); }
    match ParticleSimulation2D::with_seed_source(target.dt, || 0) {
        Ok(mut simulation) => {
            let config = ParticleSystem2D { play_on_awake: false, ..target.config.clone() };
            simulation.sync_inputs([input(target, &config)]);
            simulation.emitter(EMITTER).and_then(|emitter| emitter.diagnostic).map(|diagnostic| diagnostic.to_string())
        }
        Err(error) => Some(error.to_string()),
    }
}

pub(super) fn simulation(target: &Target, seeds: SessionSeeds) -> ParticleSimulation2D {
    let mut children = seeds.children.into_iter();
    let parent_is_trigger_only = target.config.trigger_only;
    let mut simulation = ParticleSimulation2D::with_seed_sources(target.dt, move || seeds.parent, move || {
        if parent_is_trigger_only { seeds.parent } else { children.next().expect("at most two preview targets") }
    })
        .expect("validated preview step");
    let config = ParticleSystem2D { play_on_awake: false, ..target.config.clone() };
    let mut inputs = vec![(target.entity, input(target, &config))];
    inputs.extend(target.references.iter().enumerate().filter_map(|(index, reference)| reference.input(index, target.entity)));
    inputs.sort_unstable_by_key(|(entity, input)| (input.hierarchy_order, entity.to_bits()));
    let records = target.record_id.filter(|id| !target.references.iter().any(|reference| reference.record_id == *id)).map(|id| (id, EMITTER));
    let referenced = target.references.iter().enumerate().filter_map(|(index, reference)| {
        let entity = reference.entity?;
        Some((reference.record_id, if entity == target.entity { EMITTER } else { index as u64 + 1 }))
    });
    simulation.sync_inputs_with_record_ids(inputs.into_iter().enumerate().map(|(order, (_, input))| EmitterInput2D { hierarchy_order: order as u32, ..input }), records.into_iter().chain(referenced));
    simulation.capture_collision_trace(config.collision.enabled);
    assert!(simulation.play(EMITTER), "validated preview emitter starts at F0");
    debug_assert_eq!(simulation.actual_seed(EMITTER), Some(seeds.parent));
    simulation
}

pub(super) fn diagnostic(simulation: &ParticleSimulation2D) -> Option<&ParticleDiagnostic2D> { simulation.emitter(EMITTER)?.diagnostic }

pub(super) fn step(simulation: &mut ParticleSimulation2D, snapshot: Option<&ParticleQuerySnapshot2D>) {
    if let Some(snapshot) = snapshot { simulation.step_with_collision(snapshot); } else { simulation.step(); }
}

pub(crate) fn sync(state: &mut EditorState, app: &mut App, now: Instant) {
    if state.is_playing { return; }
    let time = app.world.resource::<Time>();
    let (dt, max_steps) = (time.fixed_step_seconds(), time.max_fixed_substeps);
    let collision_draft = crate::inspector_particle_2d::collision::preview_override(state);
    let current = state.selected.and_then(|entity| {
        let config = app.world.get::<ParticleSystem2D>(entity)?;
        let name = app.world.get::<SceneName>(entity).map_or("Emitter", |name| name.0.as_str());
        let transform = app.world.get::<WorldTransform>(entity);
        let pose = transform.map_or(Mat4::IDENTITY, WorldTransform::to_mat4);
        let active = EditorState::is_entity_active(app, entity);
        let draft = collision_draft.map(|collision| ParticleSystem2D { collision, ..config.clone() });
        Some((entity, config, draft, name, pose, transform.is_some(), active))
    });
    let preview = &mut state.particle_preview;
    match current {
        Some((entity, config, draft, name, pose, has_pose, active)) => {
            let config = draft.as_ref().unwrap_or(config);
            let references = references(app, config);
            let record_id = app.world.get::<SceneRecordId>(entity).map(|record| record.0);
            let order = app.world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0);
            let previous = preview.target.as_mut();
            if let Some(target) = previous && target.same_inputs(entity, config, pose, has_pose, active, dt)
                && target.references == references && (references.is_empty() || target.order == order) {
                if target.name != name { target.name = name.to_owned(); }
                target.record_id = record_id;
            } else {
                let mut target = Target { entity, name: name.to_owned(), config: config.clone(), pose, has_pose, dt, active, error: None,
                    order, record_id, references: references.into_iter().map(Reference::into_owned).collect() };
                target.error = validate(&target);
                let invalid = target.error.as_deref().filter(|error| error.starts_with("Invalid particle settings"));
                let warning = match invalid {
                    Some(error) if preview.invalid_settings.get(&entity).is_none_or(|prior| prior != error) => {
                        preview.invalid_settings.insert(entity, error.to_owned());
                        Some(format!("Particle Preview · {name} · {error}"))
                    }
                    None => {
                        preview.invalid_settings.remove(&entity);
                        None
                    }
                    _ => None,
                };
                let snapshot = preview.collision_query.take();
                preview.replace_target(Some(target));
                preview.collision_query = snapshot;
                if let Some(warning) = warning { state.log("WARN", warning); }
            }
        }
        None => preview.replace_target(None),
    }
    let visible = state.dock.is_tab_active("scene_view") && !state.tools.frame_dbg.frozen(0);
    let preview = &mut state.particle_preview;
    let refresh_after_stop = std::mem::take(&mut preview.refresh_after_stop);
    if preview.target.as_ref().is_some_and(|target| target.config.collision.enabled || target.references.iter().any(|reference| {
        reference.awake_config(target.entity).is_some_and(|config| config.collision.enabled)
    })) {
        if refresh_after_stop { preview.collision_query = None; }
        let changed = ParticleQuerySnapshot2D::refresh(&mut preview.collision_query, &mut app.world);
        if changed && !refresh_after_stop && let Some(target) = preview.target.take() {
            let snapshot = preview.collision_query.take();
            // A replay or completed frame from an older geometry is no longer current.
            preview.replace_target(Some(target));
            preview.collision_query = snapshot;
        }
    } else {
        preview.collision_query = None;
    }
    if visible && preview.input.focus.is_some() && (state.focus_panel != FocusPanel::Scene || state.active_modal != ActiveModal::None) {
        input::blur(preview);
    }
    preview.update(now, visible, max_steps);
}

pub(crate) struct SceneQuads<'a> {
    pub(crate) entity: Entity,
    pub(crate) order: World2dOrder,
    pub(crate) config: &'a ParticleSystem2D,
    pub(crate) quads: &'a [ParticleQuad2D],
}

#[cfg(test)]
impl SceneQuads<'_> {
    pub(crate) fn draw_frame(&self, sprite: &ParticleSpriteState) -> ParticleDrawFrame2D {
        let mut quads = Vec::new();
        let Some(batch) = append_particle_quads(&mut quads, self.quads, self.config.blend_mode, sprite) else { return ParticleDrawFrame2D::default(); };
        ParticleDrawFrame2D::from_preview_with_light_mode(quads, self.order, batch.blend, self.config.light_mode)
    }
}

pub(crate) fn scene_quads<'a>(state: &'a EditorState, app: &'a App, view_id: u32) -> Option<SceneQuads<'a>> {
    scene_batches(state, app, view_id).find(|draw| Some(draw.entity) == state.selected)
}

pub(crate) fn scene_batches<'a>(state: &'a EditorState, app: &'a App, view_id: u32) -> impl Iterator<Item = SceneQuads<'a>> {
    let preview = &state.particle_preview;
    let target = preview.playable_target().filter(|target| view_id == 0 && !state.is_playing && !state.tools.frame_dbg.frozen(0)
        && Some(target.entity) == state.selected && !state.hidden_entities.contains(&target.entity.to_bits()));
    target.into_iter().flat_map(|target| {
        let parent = std::iter::once((target.entity, input(target, &target.config)));
        parent.chain(target.references.iter().enumerate().filter_map(|(index, reference)| reference.input(index, target.entity)))
    }).filter_map(move |(entity, input)| {
        if state.hidden_entities.contains(&entity.to_bits()) { return None; }
        let (config, quads) = (input.config, preview.emitter_quads(input.key));
        if quads.is_empty() && !(input.key == EMITTER && config.flipbook.enabled && config.flipbook.frames.is_empty()) { return None; }
        let key = world_sort_key(&config.sorting_layer, config.order_in_layer, input.world_transform.w_axis.z, entity, app.world.get::<HierarchyOrder>(entity));
        Some(SceneQuads { entity, order: World2dOrder::new(key, entity, World2dDrawKind::Particle), config, quads })
    })
}
