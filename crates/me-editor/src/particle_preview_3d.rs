//! Adapt the shared 3D simulation to the selected Scene emitter.

use super::{ParticlePreview, Target, input::Control, scene::EMITTER};
use crate::{state::{EditorState, FocusPanel}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_render::sprite_assets::SpriteReference;
use me_ui::{UiStyle, UiTree};
use me_physics::PhysicsWorld3D;
use me_vfx::{ParticleCollisionQuery3D, ParticleContact3D, EmitterInput3D, ParticleDiagnostic3D, ParticleSimulation3D, ParticleSystem3D};
use std::cell::{Cell, RefCell};

/// Preview simulations use a stable private key. Sweep against scene entity identities.
pub(super) struct Collision<'a> { pub(super) physics: &'a PhysicsWorld3D, pub(super) entity: me_ecs::Entity }

impl ParticleCollisionQuery3D for Collision<'_> {
    fn sweep(&self, _key: u64, from: me_base::Vec3, direction: me_base::Vec3, distance: f32, radius: f32, layers: u32) -> Option<ParticleContact3D> {
        self.physics.sweep(self.entity.to_bits(), from, direction, distance, radius, layers)
    }
}

fn sync_input(sim: &mut ParticleSimulation3D, target: &Target, config: &ParticleSystem3D) {
    let config = ParticleSystem3D { play_on_awake: false, ..config.clone() };
    sim.sync_inputs_with_modules([(EmitterInput3D { key: EMITTER, hierarchy_order: target.order, hierarchy_active: target.active, config: &config, world_transform: target.pose }, target.modules_3d.as_ref())]);
}

pub(super) fn sync_pose(sim: &mut ParticleSimulation3D, target: &Target, config: &ParticleSystem3D) -> Option<String> {
    sync_input(sim, target, config);
    sim.emitter(EMITTER)?.diagnostic.filter(|diagnostic| matches!(diagnostic, ParticleDiagnostic3D::InvalidTransform)).map(ToString::to_string)
}

pub(super) fn validate(target: &Target, config: &ParticleSystem3D) -> Option<String> {
    if let Err(error) = config.validate() { return Some(format!("Invalid particle settings · {error}")); }
    if !config.enabled { return Some("Particle System 3D is disabled.".into()); }
    if !target.active { return Some("Emitter is inactive in the Hierarchy.".into()); }
    if !target.has_pose { return Some("Emitter has no world transform.".into()); }
    let mut sim = match ParticleSimulation3D::new_preview(target.dt) {
        Ok(sim) => sim,
        Err(error) => return Some(error.to_string()),
    };
    sync_input(&mut sim, target, config);
    sim.emitter(EMITTER)?.diagnostic.map(ToString::to_string)
}

pub(super) fn simulation(target: &Target, config: &ParticleSystem3D) -> ParticleSimulation3D {
    let mut sim = ParticleSimulation3D::new_preview(target.dt).expect("validated preview step");
    sync_input(&mut sim, target, config);
    assert!(sim.play(EMITTER), "validated preview emitter starts at F0");
    sim
}

pub(super) fn finished(sim: &ParticleSimulation3D) -> bool {
    let Some(emitter) = sim.emitter(EMITTER) else { return false };
    let duration = (emitter.config.duration / sim.fixed_dt()).round().max(1.0) as u64;
    !emitter.config.looping && emitter.fixed_step >= duration && emitter.stats.alive == 0
}

pub(crate) fn texture_reference(preview: &ParticlePreview) -> Option<SpriteReference> {
    let config = preview.target.as_ref()?.config.three_d()?;
    let reference = SpriteReference { guid: config.sprite_guid, path: config.sprite_path.clone(), slice_id: config.sprite_slice_id };
    (!reference.is_empty()).then_some(reference)
}

struct InspectorField {
    name: String,
    group: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct InspectorReveal {
    field: RefCell<Option<InspectorField>>,
    open: Cell<Option<&'static str>>,
}

pub(super) fn locate(state: &mut EditorState, app: &mut App) {
    if let Some(group) = state.particle_preview.inspector_reveal.open.take() {
        crate::control_actions::handle_unity_command(group, state, app, None);
    }
    let preview = &mut state.particle_preview;
    let Some(action) = preview.input.locate.take() else { return };
    let Some(target) = preview.target.as_ref() else { return };
    let Some(config) = target.config.three_d() else { return };
    let entity = target.entity;
    let renderer = Some("Particle3DFoldRenderer");
    let main = Some("Particle3DFoldMain");
    let (field, group) = match action {
        Control::LocateTexture => ("Particle3DTexture".into(), renderer),
        Control::LocateBudget => ("Particle3DField_max_particles".into(), renderer),
        Control::LocateIssue if !config.enabled => ("Particle3DEnabled".into(), main),
        Control::LocateIssue if !target.active => ("InspActiveToggle".into(), None),
        Control::LocateIssue => match config.validate() {
            Ok(()) => ("Fold_Transform".into(), None),
            Err(error) => {
                let root = error.field.split(['[', '.']).next().unwrap_or_default();
                match root {
                    "sprite_path" => ("Particle3DTexture".into(), renderer),
                    "max_particles" => ("Particle3DField_max_particles".into(), renderer),
                    "bursts" | "rate_per_second" => (format!("Particle3DField_{}", error.field), Some("Particle3DFoldEmission")),
                    "color_gradient" => ("Particle3DColorCurve".into(), Some("Particle3DFoldOverLifetime")),
                    "size_curve" => ("Particle3DSizeCurve".into(), Some("Particle3DFoldOverLifetime")),
                    "direction" if error.field == root => ("Particle3DField_direction[0]".into(), main),
                    _ => (format!("Particle3DField_{}", error.field), main),
                }
            }
        },
        _ => return,
    };
    if state.inspected_entity() != Some(entity) { return; }
    let preview = &mut state.particle_preview;
    if preview.replay.is_some() { preview.cancel_pending(); }
    preview.input.hide();
    if !state.dock.is_tab_active("inspector") {
        if state.dock.maximized.is_some() { state.dock.maximized = None; }
        state.open_dock_panel("inspector", "Inspector", &[]);
    }
    state.focus_panel = FocusPanel::Inspector;
    let reveal = match action {
        Control::LocateBudget => Some("Particle3DRevealMaxAlive"),
        Control::LocateTexture => Some("Particle3DRevealTexture"),
        _ => None,
    };
    if let Some(command) = reveal && crate::control_actions::handle_unity_command(command, state, app, None) { return; }
    state.particle_preview.inspector_reveal.field.replace(Some(InspectorField { name: field, group }));
}

pub(crate) fn reveal_inspector(tree: &mut UiTree, state: &EditorState) -> bool {
    let reveal = &state.particle_preview.inspector_reveal;
    let Some(field) = reveal.field.take() else { return false };
    if let Some(group) = field.group && find_rect(tree, &field.name).is_none() {
        let component = "Particle3DFoldComponent";
        let fold = if find_rect(tree, component).is_some() && find_rect(tree, group).is_none() {
            Some(component)
        } else if find_rect(tree, group).is_some() && find_rect(tree, &format!("{group}::body")).is_none() {
            Some(group)
        } else { None };
        if let Some(fold) = fold {
            reveal.open.set(Some(fold));
            reveal.field.replace(Some(field));
            return false;
        }
    }
    let anchor = tree.iter().find_map(|(id, node)| (node.name == field.name).then_some(id))
        .or_else(|| tree.iter().find_map(|(id, node)| (Some(node.name.as_str()) == field.group).then_some(id)));
    let (Some(anchor), Some(body)) = (anchor, find_rect(tree, "InspectorBody")) else { return false };
    let Some((content, style)) = tree.iter().find_map(|(id, node)| (node.name == "InspectorContent").then_some((id, node.style))) else { return false };
    let anchor_node = tree.get(anchor).unwrap();
    let rect = anchor_node.computed_rect;
    let style_anchor = anchor_node.style;
    let offset = style.absolute_pos.map_or(0.0, |pos| -pos[1]);
    let max = (tree.get(content).unwrap().computed_rect.height - body.height).max(0.0);
    let scroll = (offset + rect.y - body.y - (body.height - rect.height).max(0.0) * 0.5).clamp(0.0, max);
    state.script_ui.reveal_scroll.set(Some(scroll));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
    tree.set_style(anchor, UiStyle { border_width: 1.0, border_color: pk::PINK, ..style_anchor });
    true
}
