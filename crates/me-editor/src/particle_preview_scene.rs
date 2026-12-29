//! Synchronize the selected editor emitter and expose its last completed Scene draw.

use super::{Config, PreviewKind, SessionSeeds, Target, input, three_d};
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
use me_physics::{ParticleQuerySnapshot2D, PhysicsSettings3D};
use me_vfx::{EmitterInput2D, EmitterTrails2D, ParticleDiagnostic2D, ParticleQuad2D, ParticleSimulation2D, ParticleSimulation3D, ParticleSystem2D, ParticleSystem3D};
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

fn validate(target: &Target, config: &ParticleSystem2D) -> Option<String> {
    if let Err(error) = config.validate() { return Some(format!("Invalid particle settings · {error}")); }
    if !config.enabled { return Some("Particle System 2D is disabled.".into()); }
    if !target.active { return Some("Emitter is inactive in the Hierarchy.".into()); }
    if !target.has_pose { return Some("Emitter has no world transform.".into()); }
    match ParticleSimulation2D::with_seed_source(target.dt, || 0) {
        Ok(mut simulation) => {
            let config = ParticleSystem2D { play_on_awake: false, ..config.clone() };
            simulation.sync_inputs([input(target, &config)]);
            simulation.emitter(EMITTER).and_then(|emitter| emitter.diagnostic).map(|diagnostic| diagnostic.to_string())
        }
        Err(error) => Some(error.to_string()),
    }
}

pub(super) fn simulation(target: &Target, config: &ParticleSystem2D, seeds: SessionSeeds) -> ParticleSimulation2D {
    let mut children = seeds.children.into_iter();
    let parent_is_trigger_only = config.trigger_only;
    let mut simulation = ParticleSimulation2D::with_seed_sources(target.dt, move || seeds.parent, move || {
        if parent_is_trigger_only { seeds.parent } else { children.next().expect("at most two preview targets") }
    })
        .expect("validated preview step");
    let config = ParticleSystem2D { play_on_awake: false, ..config.clone() };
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

pub(crate) fn selected_kind(state: &EditorState, app: &App, entity: Entity) -> Option<PreviewKind> {
    let two_d = app.world.get::<ParticleSystem2D>(entity).is_some();
    let three_d = app.world.get::<ParticleSystem3D>(entity).is_some();
    match (two_d, three_d) {
        (true, true) => Some(state.particle_preview.kinds.get(&entity).copied().unwrap_or(PreviewKind::TwoD)),
        (true, false) => Some(PreviewKind::TwoD),
        (false, true) => Some(PreviewKind::ThreeD),
        (false, false) => None,
    }
}

pub(crate) fn select_kind(state: &mut EditorState, app: &App, entity: Entity, kind: PreviewKind) -> bool {
    let exists = match kind {
        PreviewKind::TwoD => app.world.get::<ParticleSystem2D>(entity).is_some(),
        PreviewKind::ThreeD => app.world.get::<ParticleSystem3D>(entity).is_some(),
    };
    if state.is_playing || !exists { return false; }
    if state.inspected_entity() == Some(entity) && selected_kind(state, app, entity) != Some(kind) {
        state.particle_preview.reset_session();
    }
    state.particle_preview.kinds.insert(entity, kind);
    true
}

pub(crate) fn sync(state: &mut EditorState, app: &mut App, now: Instant) {
    if state.is_playing { return; }
    let time = app.world.resource::<Time>();
    let (dt, max_steps) = (time.fixed_step_seconds(), time.max_fixed_substeps);
    let owner = state.inspected_entity();
    if owner.is_some_and(|entity| app.world.get::<ParticleSystem3D>(entity).is_some())
        && let Err(error) = me_scene::particle_modules_3d::sync_project(&mut app.world, &state.project_root, state.asset_index_revision) { state.log("WARN", error); }
    let collision_draft = owner.and_then(|entity| {
        let config = app.world.get::<ParticleSystem2D>(entity)?;
        crate::inspector_particle_2d::collision::preview_override(state, entity, config.collision)
    });
    let current = owner.and_then(|entity| {
        let kind = selected_kind(state, app, entity)?;
        let name = app.world.get::<SceneName>(entity).map_or("Emitter", |name| name.0.as_str());
        let transform = app.world.get::<WorldTransform>(entity);
        let pose = transform.map_or(Mat4::IDENTITY, WorldTransform::to_mat4);
        let active = EditorState::is_entity_active(app, entity);
        Some((entity, kind, name, pose, transform.is_some(), active))
    });
    let preview = &mut state.particle_preview;
    match current {
        Some((entity, kind, name, pose, has_pose, active)) => {
            if let Some(remembered) = preview.kinds.get_mut(&entity) { *remembered = kind; }
            let two_d = (kind == PreviewKind::TwoD).then(|| app.world.get::<ParticleSystem2D>(entity).unwrap());
            let draft = two_d.zip(collision_draft).map(|(config, collision)| ParticleSystem2D { collision, ..config.clone() });
            let two_d = draft.as_ref().or(two_d);
            let three_d = (kind == PreviewKind::ThreeD).then(|| app.world.get::<ParticleSystem3D>(entity).unwrap());
            let modules_3d = three_d.and_then(|_| app.world.get::<me_vfx::ParticleModules3D>(entity));
            let references = two_d.map_or_else(Vec::new, |config| references(app, config));
            let record_id = app.world.get::<SceneRecordId>(entity).map(|record| record.0);
            let order = app.world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0);
            if let Some(target) = &preview.target && target.same_context(entity, has_pose, active, dt)
                && target.config.two_d() == two_d && same_3d_config(target.config.three_d(), three_d)
                && target.modules_3d.as_ref() == modules_3d
                && (three_d.is_some() || target.same_pose(pose))
                && target.references == references && (references.is_empty() || target.order == order) {
                if !target.same_pose(pose) { preview.sync_3d_pose(pose, order); }
                let target = preview.target.as_mut().unwrap();
                if target.name != name { target.name = name.to_owned(); }
                target.record_id = record_id;
            } else {
                let config = two_d.map_or_else(|| Config::ThreeD(three_d.unwrap().clone()), |config| Config::TwoD(config.clone()));
                let mut target = Target { entity, name: name.to_owned(), config, pose, has_pose, dt, active, error: None,
                    order, record_id, references: references.into_iter().map(Reference::into_owned).collect(), modules_3d: modules_3d.cloned() };
                target.error = match &target.config {
                    Config::TwoD(config) => validate(&target, config),
                    Config::ThreeD(config) => three_d::validate(&target, config),
                };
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
        None => {
            if let Some(entity) = owner { preview.kinds.remove(&entity); }
            preview.replace_target(None);
        }
    }
    three_d::locate(state, app);
    let visible = state.dock.is_tab_active("scene_view") && !state.tools.frame_dbg.frozen(0);
    let preview = &mut state.particle_preview;
    let refresh_after_stop = std::mem::take(&mut preview.refresh_after_stop);
    if preview.target.as_ref().is_some_and(|target| target.config.two_d().is_some_and(|config| config.collision.enabled) || target.references.iter().any(|reference| {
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
    if preview.target.as_ref().and_then(|target| target.modules_3d.as_ref()).is_some_and(|modules| modules.collision.enabled)
        && app.world.contains_resource::<PhysicsSettings3D>() {
        if refresh_after_stop { preview.collision_query_3d = None; }
        let changed = preview.collision_query_3d.get_or_insert_with(Default::default).sync_query_scene(&mut app.world);
        if changed && !refresh_after_stop && (preview.completed.is_some() || preview.replay.is_some()) && let Some(target) = preview.target.take() {
            let snapshot = preview.collision_query_3d.take();
            preview.replace_target(Some(target));
            preview.collision_query_3d = snapshot;
        }
    } else {
        preview.collision_query_3d = None;
    }
    if visible && preview.input.focus.is_some() && (state.focus_panel != FocusPanel::Scene || state.active_modal != ActiveModal::None) {
        input::blur(preview);
    }
    preview.update(now, visible, max_steps);
}

pub(super) fn same_3d_config(old: Option<&ParticleSystem3D>, new: Option<&ParticleSystem3D>) -> bool {
    old == new || old.zip(new).is_some_and(|(old, new)| old.validate().is_err() && new.validate().is_err()
        && ron::to_string(old).is_ok_and(|old| ron::to_string(new).is_ok_and(|new| old == new)))
}

pub(crate) fn scene_simulation_3d<'a>(state: &'a EditorState, app: &App, view_id: u32) -> Option<&'a ParticleSimulation3D> {
    let preview = &state.particle_preview;
    let target = preview.playable_target()?;
    if view_id != 0 || state.is_playing || state.tools.frame_dbg.frozen(0) || !state.dock.is_tab_active("scene_view")
        || Some(target.entity) != state.inspected_entity() || state.hidden_entities.contains(&target.entity.to_bits())
        || selected_kind(state, app, target.entity) != Some(PreviewKind::ThreeD) { return None; }
    preview.completed.as_ref()?.simulation.three_d()
}

pub(crate) struct SceneQuads<'a> {
    pub(crate) entity: Entity,
    pub(crate) order: World2dOrder,
    pub(crate) config: &'a ParticleSystem2D,
    pub(crate) quads: &'a [ParticleQuad2D],
    pub(crate) trails: Option<EmitterTrails2D<'a>>,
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
    scene_batches(state, app, view_id).find(|draw| Some(draw.entity) == state.inspected_entity())
}

pub(crate) fn scene_batches<'a>(state: &'a EditorState, app: &'a App, view_id: u32) -> impl Iterator<Item = SceneQuads<'a>> {
    let preview = &state.particle_preview;
    let target = preview.playable_target().filter(|target| view_id == 0 && !state.is_playing && !state.tools.frame_dbg.frozen(0)
        && Some(target.entity) == state.inspected_entity() && !state.hidden_entities.contains(&target.entity.to_bits()));
    target.into_iter().filter_map(|target| Some((target, target.config.two_d()?))).flat_map(|(target, config)| {
        let parent = std::iter::once((target.entity, input(target, config)));
        parent.chain(target.references.iter().enumerate().filter_map(|(index, reference)| reference.input(index, target.entity)))
    }).filter_map(move |(entity, input)| {
        if state.hidden_entities.contains(&entity.to_bits()) { return None; }
        let (config, quads) = (input.config, preview.emitter_quads(input.key));
        let trails = preview.completed.as_ref().and_then(|frame| frame.simulation.two_d()?.trails(input.key));
        if quads.is_empty() && trails.is_none() && !(input.key == EMITTER && config.flipbook.enabled && config.flipbook.frames.is_empty()) { return None; }
        let key = world_sort_key(&config.sorting_layer, config.order_in_layer, input.world_transform.w_axis.z, entity, app.world.get::<HierarchyOrder>(entity));
        Some(SceneQuads { entity, order: World2dOrder::new(key, entity, World2dDrawKind::Particle), config, quads, trails })
    })
}
