use crate::insp_widgets::{checkbox_property, checkbox_value, compact_inspector_section, inspector_available_width, section_body, section_fold};
use crate::inspector_actions::components::edit_lock;
use crate::{kit, state::{EditorState, tag_layers::layer_label}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_render::{DecalProjector, DirectionalLight, PointLight, RenderTargetLayers3D, SpotLight};
use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch};
use me_ui::{UiNodeId, UiTree};
use std::cell::RefCell;

const FOLD: &str = "RenderTargetLayers3DFold";
const EDIT: &str = "RenderTargetLayers3DEdit@";

#[derive(Default)]
pub(crate) struct SelectionSnapshot(RefCell<Published>);

#[derive(Default)]
struct Published {
    revision: u64,
    targets: Vec<Entity>,
    visible: bool,
}

impl SelectionSnapshot {
    pub(crate) fn begin_layout(&self) {
        let mut snapshot = self.0.borrow_mut();
        // Keep IDs stable over consecutive layouts of the same controls.
        if !snapshot.visible { snapshot.targets.clear(); }
        snapshot.visible = false;
    }

    pub(crate) fn invalidate_changed_targets(&self, targets: &[Entity]) {
        let mut snapshot = self.0.borrow_mut();
        if snapshot.targets != targets {
            snapshot.targets.clear();
            snapshot.visible = false;
        }
    }

    fn publish(&self, targets: &[Entity]) -> u64 {
        let mut snapshot = self.0.borrow_mut();
        if snapshot.targets != targets {
            snapshot.revision = snapshot.revision.wrapping_add(1);
            snapshot.targets.clear();
            snapshot.targets.extend_from_slice(targets);
        }
        snapshot.visible = true;
        snapshot.revision
    }

    fn matches(&self, revision: u64, targets: &[Entity]) -> bool {
        let snapshot = self.0.borrow();
        snapshot.visible && snapshot.revision == revision && snapshot.targets == targets
    }
}

fn supports(app: &App, owner: Entity) -> bool {
    app.world.get::<DirectionalLight>(owner).is_some() || app.world.get::<PointLight>(owner).is_some()
        || app.world.get::<SpotLight>(owner).is_some() || app.world.get::<DecalProjector>(owner).is_some()
}

fn current(app: &App, owner: Entity) -> u32 {
    app.world.get::<RenderTargetLayers3D>(owner).copied().unwrap_or_default().mask
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    build_for(tree, app, state, parent, &[owner]);
}

pub(crate) fn build_selection(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId) {
    build_for(tree, app, state, parent, state.inspected_entities());
}

fn build_for(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, targets: &[Entity]) {
    if targets.is_empty() || !targets.iter().all(|&target| supports(app, target)) { return; }
    if !section_fold(tree, state, parent, FOLD, "3D Target Layers", state.canvas_fields_folded.contains(FOLD)) { return; }
    let enabled = targets.iter().all(|&target| edit_lock(state, target).is_empty());
    let revision = if enabled { state.render_target_layers_inspector.publish(targets) } else { 0 };
    let prefix = format!("{EDIT}{revision}@");
    let body = section_body(tree, "RenderTargetLayers3DBody");
    tree.add_child(parent, body);
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    if enabled { draw_buttons(tree, state, body, &prefix, width); }
    let (all, any) = targets.iter().map(|&target| current(app, target)).fold((u32::MAX, 0), |(all, any), mask| (all & mask, any | mask));
    for layer in 0..32 {
        let id = format!("{prefix}{layer}");
        let label = layer_label(state, layer);
        let bit = 1 << layer;
        let value = if all & bit != 0 { Some(true) } else if any & bit == 0 { Some(false) } else { None };
        let row = checkbox_property(tree, body, &format!("{id}_Row"), &label, 0.0);
        let control = checkbox_value(tree, &id, value, enabled);
        tree.get_mut(control).unwrap().accessible_label = Some(label);
        tree.add_child(row, control);
    }
}

fn draw_buttons(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, width: f32) {
    let actions = [("all", "Select All"), ("none", "Clear All")];
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let needed = actions.iter().map(|&(_, label)| kit::text_btn_width(label, false, false)).sum::<f32>() + 4.0;
    let row = if width - left - right >= needed {
        let row = kit::row(tree, "RenderTargetLayers3DActions", 22.0, 4.0, [0.0; 2]);
        tree.add_child(parent, row);
        row
    } else { parent };
    for (action, label) in actions {
        let button = kit::text_btn(tree, state, &format!("{prefix}{action}"), None, label, false, 22.0, true, false, pk::TEXT);
        tree.add_child(row, button);
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD {
        if state.canvas_fields_folded.remove(FOLD) {
            state.render_target_layers_inspector.invalidate_changed_targets(&[]);
        } else { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    let Some(command) = name.strip_prefix(EDIT) else { return false; };
    let Some((revision, action)) = command.split_once('@') else { return true; };
    let Ok(revision) = revision.parse::<u64>() else { return true; };
    let targets = state.inspected_entities();
    if state.canvas_fields_folded.contains(FOLD) && state.audio.deferred.is_none() && !(state.inspector_locked && state.locked_asset.is_some())
        && crate::inspector_panel::asset_lock::selected_preview(state).is_none() && state.render_target_layers_inspector.matches(revision, targets) {
        apply(state, app, action);
    }
    true
}

fn apply(state: &mut EditorState, app: &mut App, action: &str) {
    let targets = state.inspected_entities();
    if !targets.iter().all(|&target| supports(app, target) && edit_lock(state, target).is_empty()) { return; }
    let (clear, set) = match action {
        "all" => (0, u32::MAX),
        "none" => (u32::MAX, 0),
        layer => {
            let Some(bit) = layer.parse::<u32>().ok().and_then(|layer| 1u32.checked_shl(layer)) else { return; };
            if targets.iter().all(|&target| current(app, target) & bit != 0) { (bit, 0) } else { (0, bit) }
        }
    };
    let ops: Vec<_> = targets.iter().filter_map(|&target| {
        let past = current(app, target);
        let mask = (past & !clear) | set;
        (mask != past).then(|| SceneOp::SetCanvasComponent {
            entity_bits: target.to_bits(),
            component: Box::new(CanvasComponentEdit::RenderTargetLayers3D(Some(RenderTargetLayers3D { mask }))),
        })
    }).collect();
    if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: "Edit 3D Target Layers".into(), ops }); }
}

#[cfg(test)]
#[path = "inspector_render_layers_3d_tests.rs"]
mod tests;
