use super::{ActiveModal, EditorState, writable};
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneLayer, SceneOp, SceneTag, TransactionBatch, transaction::CanvasComponentEdit};
use std::fmt::Write;

pub(crate) fn layer_label(state: &EditorState, slot: u8) -> String {
    state.tag_layers.layer(state, slot).map_or_else(|| crate::physics_2d::layer_label(slot), |name| format!("{name} ({slot})"))
}

// Keep arbitrary names out of the command grammar. Bind to the rendered owner, slot and exact name.
fn id(owner: Entity, slot: u8, name: &str) -> String {
    let mut key = format!("ProjectNamePick_{}_{slot}_", owner.to_bits());
    for byte in name.as_bytes() { let _ = write!(&mut key, "{byte:02x}"); }
    key
}

fn extend(items: &mut Vec<MenuEntry>, mut rows: Vec<MenuEntry>, heading: &str) {
    if rows.len() <= 7 {
        items.append(&mut rows);
    } else {
        let mut start = 1;
        while !rows.is_empty() {
            let count = rows.len().min(8);
            let title = format!("{heading} {start}–{}", start + count - 1);
            items.push(submenu(format!("project-names-{start}"), None, title, rows.drain(..count).collect()));
            start += count;
        }
    }
    items.push(MenuEntry::Separator);
    items.push(item_ex("SettingsCat_Tags", None, "Edit Tags & Layers…", "", true, false));
}

fn editable(state: &EditorState, owner: Entity) -> bool {
    writable(state) && state.active_modal == ActiveModal::None && !state.multi_selected()
        && crate::inspector_actions::components::edit_lock(state, owner).is_empty()
}

pub(crate) fn append_tags(state: &EditorState, current: &str, items: &mut Vec<MenuEntry>) {
    let Some(owner) = state.inspected_entity() else { return; };
    let enabled = editable(state, owner);
    let names = &state.tag_layers;
    let rows = names.names.tags.iter().filter(|_| names.root == state.project_root).map(|name| {
        item_ex(id(owner, 0, name), Some(me_ui::icons::lucide::TAG), name.as_str(), "", enabled, current == name.as_str())
    }).collect();
    extend(items, rows, "Project tags");
}

pub(crate) fn append_layers(state: &EditorState, current: u8, items: &mut Vec<MenuEntry>) {
    let Some(owner) = state.inspected_entity() else { return; };
    let enabled = editable(state, owner);
    let rows = (super::FIRST..=super::LAST).filter_map(|slot| {
        let name = state.tag_layers.layer(state, slot)?;
        Some(item_ex(id(owner, slot, name), None, name, format!("Layer {slot}"), enabled, current == slot))
    }).collect();
    extend(items, rows, "Project layers");
}

pub(crate) fn assign(state: &mut EditorState, app: &mut App, owner: Entity, command: &str) -> bool {
    if !command.starts_with("ProjectNamePick_") { return false; }
    if !editable(state, owner) || state.inspected_entity() != Some(owner) || app.world.get_entity(owner).is_err() { return true; }
    let settings = &state.tag_layers;
    if let Some(name) = settings.names.tags.iter().find(|name| id(owner, 0, name) == command).cloned() {
        if app.world.get::<SceneTag>(owner).is_some_and(|tag| tag.0 == name) { return true; }
        if !crate::prefab_input::edit(state, app, owner, "tag", &name) {
            let edit = CanvasComponentEdit::Tag(Some(SceneTag(name)));
            crate::canvas_ops::edit_components(state, app, owner, "Set GameObject Tag", [edit]);
        }
    } else if let Some(slot) = settings.names.layers.iter().find_map(|(slot, name)| (id(owner, *slot, name) == command).then_some(*slot)) {
        if app.world.get::<SceneLayer>(owner).is_some_and(|layer| layer.0 == slot) { return true; }
        if !crate::prefab_input::edit(state, app, owner, "layer", &slot) {
            if crate::inspector_components::physics_3d::has_physics(&app.world, owner) {
                crate::inspector_components::physics_3d::set_layer(state, app, owner, slot);
            } else {
                let op = SceneOp::SetSceneLayer { entity_bits: owner.to_bits(), layer: slot };
                let _ = state.commit_tx(app, TransactionBatch { label: "Set GameObject Layer".into(), ops: vec![op] });
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tag_layers;
    use me_ecs::{LocalTransform, SceneRecordId};
    use me_scene::{PrefabInstanceNode, TransactionLog};

    #[test]
    fn project_name_picker_preserves_prefab_overrides_and_rejects_stale_edits() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = stage.path().canonicalize().unwrap();
        let mut state = EditorState::for_project(root.clone(), root);
        let mut app = crate::build_editor_shell_app(true);
        let source_entity = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(771))).id();
        let record = me_scene::capture_scene_document(&mut app.world, "Names").entities.into_iter()
            .find(|record| record.stable_id == 771).unwrap();
        let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Names".into(), entities: vec![record] };
        let source = me_scene::PrefabSourceRef { guid: None, path: "assets/Names.prefab.ron".into() };
        let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[0];
        state.select_entity(Some(linked), &app);
        tag_layers::open(&mut state);
        for (field, value, save) in [("TagManagerTag", "Probe", "TagManagerAdd"), ("TagManagerLayer", "Fog", "TagManagerSaveLayer")] {
            tag_layers::command(&mut state, field);
            tag_layers::insert(&mut state, value);
            tag_layers::command(&mut state, save);
        }
        let path = state.project_root.join("ProjectSettings/TagManager.ron");
        let before = std::fs::read(&path).unwrap();
        state.is_playing = true;
        tag_layers::command(&mut state, "TagManagerUnlist");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        state.is_playing = false;
        state.active_modal = ActiveModal::None;
        let depth = app.world.resource::<TransactionLog>().undo_len();
        let tag = id(linked, 0, "Probe");
        let layer = id(linked, 9, "Fog");
        state.locked_entities.insert(linked.to_bits());
        assert!(assign(&mut state, &mut app, linked, &tag));
        state.locked_entities.remove(&linked.to_bits());
        assert!(assign(&mut state, &mut app, linked, &id(source_entity, 9, "Fog")));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
        for command in [&tag, &layer] { assert!(assign(&mut state, &mut app, linked, command)); }
        let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
        assert!(fields(&app).contains("tag") && fields(&app).contains("layer"));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 2);
        state.undo(&mut app).unwrap();
        assert!(fields(&app).contains("tag") && !fields(&app).contains("layer"));
        tag_layers::open(&mut state);
        tag_layers::command(&mut state, "TagManagerLayer");
        tag_layers::insert(&mut state, "Haze");
        tag_layers::command(&mut state, "TagManagerSaveLayer");
        state.active_modal = ActiveModal::None;
        assert!(assign(&mut state, &mut app, linked, &layer));
        assert!(!fields(&app).contains("layer"));
    }
}
