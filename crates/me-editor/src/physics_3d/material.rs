//! Project picker and drop target for Collider 3D > Surface.
use super::{actions, inspector::Form};
use crate::{state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_physics::{Collider3D, ColliderMaterial3D, PhysicsCombine3D, PhysicsCombineRule3D as Rule};
use me_scene::{SceneOp, physics_material_3d};
use me_ui::{UiNodeId, UiTree};
use std::path::Path;

pub(crate) const PICK: &str = "Btn_Col3dMaterialPick";
const CLEAR: &str = "Btn_Col3dMaterialClear";
const CHOICE: &str = "Btn_Col3dMaterialSet_";
const MORE: &str = "Btn_Col3dMaterialNext";
const PREVIOUS: &str = "Btn_Col3dMaterialPrev";
const PAGE: usize = 8;
const COMBINE: [&str; 2] = ["Btn_Col3dCombineFriction", "Btn_Col3dCombineRestitution"];
const RULES: [(Rule, &str); 4] = [(Rule::Average, "Average"), (Rule::Min, "Min"), (Rule::Multiply, "Multiply"), (Rule::Max, "Max")];

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, panel: UiNodeId, entity: Entity, col: &Collider3D) {
    let state = form.state;
    let binding = form.app.world.get::<ColliderMaterial3D>(entity);
    let enabled = col.enabled && !state.is_playing;
    let page = state.physics_3d_ui.material_page.filter(|&(owner, _)| owner == entity && enabled);
    let label = binding.map_or("None · Drop .physmat.ron", |m| m.path.as_str());
    let row = form.row(tree, panel, PICK, "Physics Material", true);
    let picker = crate::insp_widgets::picker_field(tree, state, PICK, None, label, page.is_some());
    if !enabled { super::make_readonly(tree, picker); }
    tree.add_child(row, picker);
    let has_mat_path = binding.is_some_and(|m| !m.path.trim().is_empty());
    let ping = crate::insp_widgets::ping_icon_btn(tree, state, "Btn_Col3dMaterialPing", has_mat_path,
        if has_mat_path { "Locate Physics Material in Project" } else { "No physics material assigned" });
    tree.add_child(row, ping);
    if let Some(binding) = binding {
        if let Some(value) = binding.effective() {
            form.message(tree, panel, "Col3dMaterialInfo",
                &format!("Rapier uses dynamic friction. Static friction ({}) is stored only.", value.static_friction), pk::MUTED);
        } else {
            form.message(tree, panel, "Col3dMaterialError", "Unresolved material · using inline values", pk::ERR);
        }
        if enabled { form.button(tree, panel, CLEAR, "Clear Material", true); }
    }
    let Some((_, offset)) = page else { return; };
    let mut choices = state.asset_index.iter().enumerate()
        .filter(|(_, entry)| !entry.is_dir && entry.name.to_ascii_lowercase().ends_with(".physmat.ron"))
        .skip(offset).peekable();
    if offset > 0 { form.button(tree, panel, PREVIOUS, "Previous", true); }
    if offset == 0 && choices.peek().is_none() {
        form.message(tree, panel, "Col3dMaterialEmpty", "Create a Physics Material in Project.", pk::MUTED);
    }
    for (i, entry) in choices.by_ref().take(PAGE) {
        let id = format!("{CHOICE}{}_{i}", state.asset_index_revision);
        let button = form.button(tree, panel, &id, &state.rel_path(&entry.path), true);
        tree.get_mut(button).unwrap().style.width = Some((form.width - 36.0).max(50.0));
    }
    if choices.peek().is_some() { form.button(tree, panel, MORE, "Next", true); }
}

pub(super) fn build_combine(tree: &mut UiTree, form: &Form<'_>, panel: UiNodeId, entity: Entity, col: &Collider3D) {
    let state = form.state;
    let combine = form.app.world.get::<PhysicsCombine3D>(entity).copied().unwrap_or_default();
    let enabled = col.enabled && !col.is_sensor && !state.is_playing && !state.is_paused && !state.locked_entities.contains(&entity.to_bits());
    for (index, (title, rule)) in [("Friction Combine", combine.friction), ("Bounce Combine", combine.restitution)].into_iter().enumerate() {
        let id = COMBINE[index];
        let open = enabled && state.physics_3d_ui.combine_picker == Some((entity, index));
        let row = form.row(tree, panel, id, title, false);
        let label = RULES.iter().find(|(mode, _)| *mode == rule).map_or("Average", |(_, label)| *label);
        let picker = crate::insp_widgets::picker_field(tree, state, id, None, label, open);
        if !enabled { super::make_readonly(tree, picker); }
        tree.add_child(row, picker);
        if open {
            for (choice, (_, label)) in RULES.into_iter().enumerate() {
                form.button(tree, panel, &format!("{id}_{choice}"), label, true);
            }
        }
    }
}

pub(super) fn combine_command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) {
    if !app.world.get::<Collider3D>(entity).is_some_and(|col| col.enabled && !col.is_sensor)
        || state.locked_entities.contains(&entity.to_bits()) { return; }
    if let Some(index) = COMBINE.iter().position(|id| *id == name) {
        let target = (entity, index);
        state.physics_3d_ui.combine_picker = (state.physics_3d_ui.combine_picker != Some(target)).then_some(target);
        return;
    }
    let Some((owner, index)) = state.physics_3d_ui.combine_picker else { return; };
    if owner != entity { return; }
    let Some(rule) = name.strip_prefix(COMBINE[index]).and_then(|suffix| suffix.strip_prefix('_'))
        .and_then(|choice| choice.parse::<usize>().ok()).and_then(|choice| RULES.get(choice)).map(|(rule, _)| *rule)
    else { return; };
    state.physics_3d_ui.combine_picker = None;
    let mut combine = app.world.get::<PhysicsCombine3D>(entity).copied().unwrap_or_default();
    let target = if index == 0 { &mut combine.friction } else { &mut combine.restitution };
    if *target == rule { return; }
    *target = rule;
    let combine = (combine != PhysicsCombine3D::default()).then_some(combine);
    actions::commit(state, app, "Set Collider 3D Combine Rule", SceneOp::SetPhysicsCombine3D { entity_bits: entity.to_bits(), combine });
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) {
    if state.is_playing || !app.world.get::<Collider3D>(entity).is_some_and(|col| col.enabled) { return; }
    let page = state.physics_3d_ui.material_page.filter(|&(owner, _)| owner == entity);
    match name {
        PICK => state.physics_3d_ui.material_page = page.is_none().then_some((entity, 0)),
        CLEAR => bind(state, app, entity, None),
        _ => {
            let Some((_, start)) = page else { return; };
            if name == PREVIOUS || name == MORE {
                let next = if name == MORE { start.saturating_add(PAGE) } else { start.saturating_sub(PAGE) };
                state.physics_3d_ui.material_page = Some((entity, next));
                return;
            }
            let Some((revision, index)) = name.strip_prefix(CHOICE).and_then(|tail| tail.split_once('_')) else { return; };
            if revision.parse().ok() != Some(state.asset_index_revision) { return; }
            let Some(entry) = index.parse::<usize>().ok().and_then(|i| state.asset_index.get(i)) else { return; };
            let path = state.rel_path(&entry.path);
            bind(state, app, entity, Some(path));
        }
    }
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    if hit != PICK { return false; }
    if !state.is_playing && let Some(entity) = state.inspected_entity()
        && app.world.get::<Collider3D>(entity).is_some_and(|col| col.enabled)
    {
        let path = state.rel_path(path);
        bind(state, app, entity, Some(path));
    }
    true
}

fn bind(state: &mut EditorState, app: &mut App, entity: Entity, path: Option<String>) {
    let material = match path {
        Some(path) => match physics_material_3d::load(&state.project_root, &path) {
            Ok(value) => Some((path, value)),
            Err(error) => {
                state.log("ERR", format!("Cannot bind {path}: {error}"));
                return;
            }
        },
        None => None,
    };
    state.physics_3d_ui.material_page = None;
    actions::commit(state, app, "Set Collider 3D Material", SceneOp::SetColliderMaterial3D { entity_bits: entity.to_bits(), material });
}
