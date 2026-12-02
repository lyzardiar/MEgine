//! Synchronize the selected editor emitter and expose its last completed Scene draw.

use super::{Target, input};
use crate::state::{ActiveModal, EditorState, FocusPanel};
use me_app::{App, Time};
use me_base::Mat4;
#[cfg(test)]
use me_ecs::Entity;
use me_ecs::{HierarchyOrder, WorldTransform};
#[cfg(test)]
use me_render::particle_2d_assets::{ParticleSpriteState, append_particle_quads};
#[cfg(test)]
use me_render::particle_2d_frame::ParticleDrawFrame2D;
use me_render::{World2dDrawKind, World2dOrder, world_sort_key};
use me_scene::SceneName;
use me_physics::ParticleQuerySnapshot2D;
use me_vfx::{EmitterInput2D, ParticleDiagnostic2D, ParticleQuad2D, ParticleSimulation2D, ParticleSystem2D};
use std::time::Instant;

// One selected emitter belongs to this simulation. The scene entity can be remapped on Stop.
pub(super) const EMITTER: u64 = 0;

fn input<'a>(target: &Target, config: &'a ParticleSystem2D) -> EmitterInput2D<'a> {
    EmitterInput2D { key: EMITTER, hierarchy_order: 0, hierarchy_active: target.active, config, world_transform: target.pose }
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

pub(super) fn simulation(target: &Target, seed: u32) -> ParticleSimulation2D {
    let mut simulation = ParticleSimulation2D::with_seed_source(target.dt, move || seed).expect("validated preview step");
    let config = ParticleSystem2D { play_on_awake: false, ..target.config.clone() };
    simulation.sync_inputs([input(target, &config)]);
    simulation.capture_collision_trace(config.collision.enabled);
    assert!(simulation.play(EMITTER), "validated preview emitter starts at F0");
    debug_assert_eq!(simulation.actual_seed(EMITTER), Some(seed));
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
            let previous = preview.target.as_mut();
            if let Some(target) = previous && target.same_inputs(entity, config, pose, has_pose, active, dt) {
                if target.name != name { target.name = name.to_owned(); }
            } else {
                let mut target = Target { entity, name: name.to_owned(), config: config.clone(), pose, has_pose, dt, active, error: None };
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
    if preview.target.as_ref().is_some_and(|target| target.config.collision.enabled) {
        let refresh_after_stop = std::mem::take(&mut preview.refresh_after_stop);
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
    #[cfg(test)]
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

pub(crate) fn scene_quads<'a>(state: &'a EditorState, app: &App, view_id: u32) -> Option<SceneQuads<'a>> {
    if view_id != 0 || state.is_playing || state.tools.frame_dbg.frozen(0) { return None; }
    let preview = &state.particle_preview;
    let target = preview.playable_target()?;
    if Some(target.entity) != state.selected || state.hidden_entities.contains(&target.entity.to_bits()) { return None; }
    let quads = preview.quads();
    if quads.is_empty() && !(target.config.flipbook.enabled && target.config.flipbook.frames.is_empty()) { return None; }
    let key = world_sort_key(&target.config.sorting_layer, target.config.order_in_layer, target.pose.w_axis.z, target.entity, app.world.get::<HierarchyOrder>(target.entity));
    Some(SceneQuads {
        #[cfg(test)]
        entity: target.entity,
        order: World2dOrder::new(key, target.entity, World2dDrawKind::Particle), config: &target.config, quads,
    })
}
