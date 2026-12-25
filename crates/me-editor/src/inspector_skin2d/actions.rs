use super::*;
use crate::{menu_engine::{MenuEntry, item, submenu}, state::{FocusPanel, FocusedInput, OpenMenu}};
use me_asset::{AssetMeta, BoneWeight2D, ImporterKind, JointPose2D, SkinVertex2D, SpriteAssetIndex, SpriteRigAssetIndex};
use me_ecs::Entity;
use me_render::sprite_skin::{SpriteRigAssets2D, SpriteSkin2D};
use me_scene::{SceneOp, SerializedSpriteSkin2D, TransactionBatch};
use std::path::PathBuf;
use winit::keyboard::KeyCode;

pub(super) fn identity(state: &EditorState, path: &Path) -> Option<AssetMeta> {
    let meta = AssetMeta::read(path, &state.rel_path(path), ImporterKind::SpriteRig2D).ok()?;
    (meta.importer == ImporterKind::SpriteRig2D && !meta.guid.is_zero() && AssetMeta::sidecar_path(path).is_file()).then_some(meta)
}

pub(crate) fn selected(state: &EditorState) -> bool {
    !state.inspector_locked && state.selected_asset.as_deref().is_some_and(SpriteRig2DAsset::is_asset_path)
        && (matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets) || state.focus_panel == FocusPanel::Inspector && state.skin2d.inspect_asset)
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    let rig = SpriteRig2DAsset::is_asset_path(path);
    state.skin2d.inspect_asset = rig || super::swap::is_asset(path);
    if !state.skin2d.inspect_asset { return; }
    state.insp_scroll = 0.0;
    if rig && let Some(meta) = identity(state, path) {
        load_draft(state, meta.guid, path);
    }
}

pub(super) fn load_draft(state: &mut EditorState, guid: AssetGuid, path: &Path) {
    use std::collections::hash_map::Entry;
    match state.skin2d.drafts.entry(guid) {
        Entry::Vacant(entry) => { entry.insert(Draft::read(path)); }
        Entry::Occupied(mut entry) => {
            if entry.get().as_ref().is_ok_and(Draft::dirty) { return; }
            let disk = Draft::read(path);
            if entry.get().as_ref().map(|doc| &doc.disk) != disk.as_ref().map(|doc| &doc.disk) { let _ = entry.insert(disk); }
        }
    }
}

fn current(state: &EditorState) -> Option<(AssetGuid, PathBuf)> {
    let path = state.selected_asset.as_ref()?;
    Some((identity(state, path)?.guid, path.clone()))
}

fn draft_mut(state: &mut EditorState) -> Option<&mut Draft> {
    let (guid, _) = current(state)?;
    state.skin2d.drafts.get_mut(&guid)?.as_mut().ok()
}

fn create(state: &mut EditorState) {
    let folder = if state.current_dir.starts_with(&state.assets_root) { &state.current_dir } else { &state.assets_root };
    let Some(path) = (1..=10000).map(|i| folder.join(if i == 1 { "NewSpriteRig2D.spriterig.ron".into() } else { format!("NewSpriteRig2D {i}.spriterig.ron") }))
        .find(|p| !p.exists() && !AssetMeta::sidecar_path(p).exists()) else { return };
    match SpriteRig2DAsset::default().create(&state.project_root, &state.rel_path(&path)) {
        Ok(_) => {
            state.refresh_assets();
            crate::control_actions::inspect_asset(state, path);
            state.focus_panel = FocusPanel::Project;
            state.open_dock_panel("inspector", "Inspector", &["lighting"]);
            state.begin_rename_selected_asset();
        }
        Err(error) => state.log("ERR", format!("Create Sprite Rig 2D: {error}")),
    }
}

fn save(state: &mut EditorState) {
    let Some((guid, path)) = current(state) else { return };
    let _ = save_guid(state, guid, &path);
}

pub(super) fn save_guid(state: &mut EditorState, guid: AssetGuid, path: &Path) -> Result<(), SpriteRigError> {
    let relative = state.rel_path(path);
    let project = &state.project_root;
    let Some(Ok(doc)) = state.skin2d.drafts.get_mut(&guid) else {
        return Err(SpriteRigError::RigMissing { guid: Some(guid), hint: relative });
    };
    match doc.history.value.update_checked(project, &relative, guid, &doc.disk) {
        Ok(disk) => {
            doc.disk = disk;
            doc.saved = doc.history.value.clone();
            doc.result = Some(Ok("Rig saved".into()));
            state.skin2d.invalidate();
            Ok(())
        }
        Err(error) => {
            doc.result = Some(Err(error.clone()));
            doc.reveal_error();
            state.skin2d.reveal = issue_row(doc);
            Err(error)
        }
    }
}

pub(super) fn step_doc(doc: &mut Draft, redo: bool) {
    let next = doc.history.value.skeleton.next_joint_id;
    doc.history.step(redo);
    doc.validation.take();
    doc.history.value.skeleton.next_joint_id = doc.history.value.skeleton.next_joint_id.max(next);
    doc.result = None;
}

pub(crate) fn shortcut(code: KeyCode, state: &mut EditorState) -> bool {
    if state.focus_panel != FocusPanel::Inspector || !selected(state) || !matches!(code, KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY) { return false; }
    if state.is_playing { return true; }
    if code == KeyCode::KeyS { save(state); }
    else if let Some(doc) = draft_mut(state) { step_doc(doc, code == KeyCode::KeyY); }
    true
}

fn joint_picker_anchor(anchor: &str) -> bool {
    anchor.starts_with("Pick_RigJointParent_") || anchor.starts_with("Pick_VtxJoint_")
}

fn joint_choice_anchor(name: &str) -> Option<String> {
    if let Some([joint, _]) = parts(name, "RigParentPick_") {
        return Some(format!("Pick_RigJointParent_{joint}"));
    }
    let [vertex, slot, _] = parts(name, "RigWeightPick_")?;
    Some(format!("Pick_VtxJoint_{vertex}_{slot}"))
}

fn draft_revision(state: &EditorState) -> Option<u64> {
    let (guid, _) = current(state)?;
    Some(state.skin2d.drafts.get(&guid)?.as_ref().ok()?.history.revision())
}

fn current_joint_picker(state: &EditorState) -> Option<(&str, u64)> {
    let (anchor, revision) = state.skin2d.joint_picker.as_ref()?;
    (state.open_menu == OpenMenu::CanvasPicker
        && state.canvas_picker.as_deref() == Some(anchor.as_str())
        && selected(state)
        && !state.is_playing
        && draft_revision(state) == Some(*revision))
        .then_some((anchor.as_str(), *revision))
}

fn open_rig(state: &mut EditorState, app: &App) {
    let Some(owner) = state.inspected_entity() else { return };
    let Some(skin) = app.world.get::<SpriteSkin2D>(owner) else { return };
    if skin.shared_member.is_some() || !crate::inspector_actions::components::blocked(state, app, owner).is_empty() { return; }
    state.skin2d.rig_picker = Some((owner, state.asset_index_revision, skin.clone()));
    state.submenu_id = None;
    state.menu_navigation.reset();
    open(state, "Slot_Skin2dRig");
}

fn current_rig_picker(state: &EditorState) -> Option<(Entity, &SpriteSkin2D)> {
    let (owner, revision, skin) = state.skin2d.rig_picker.as_ref()?;
    (state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some("Slot_Skin2dRig")
        && Some(*owner) == state.inspected_entity() && *revision == state.asset_index_revision
        && crate::inspector_actions::components::edit_lock(state, *owner).is_empty()).then_some((*owner, skin))
}

pub(crate) fn picker_marker(state: &EditorState) -> Option<String> {
    if let Some((owner, skin)) = current_rig_picker(state) {
        return Some(format!("SkinRigPicker::{}::{:?}::{}::{}", owner.to_bits(), skin.rig_guid, state.asset_index_revision, state.canvas_picker_page));
    }
    let (anchor, revision) = current_joint_picker(state)?;
    Some(format!("RigJointPicker::{anchor}::{revision}"))
}

pub(crate) fn picker_input(state: &EditorState, name: &str) -> bool {
    name.starts_with("RigParentPick_") || name.starts_with("RigWeightPick_") || name.starts_with("SkinRigPick_")
        || (state.open_menu == OpenMenu::CanvasPicker
            && state.canvas_picker.as_deref().is_some_and(|id| id == "Slot_Skin2dRig" || joint_picker_anchor(id))
            && matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious"))
}

pub(super) fn open(state: &mut EditorState, anchor: &str) {
    state.skin2d.joint_picker = if joint_picker_anchor(anchor) {
        state.submenu_id = None;
        state.menu_navigation.reset();
        draft_revision(state).map(|revision| (anchor.to_owned(), revision))
    } else { None };
    state.canvas_picker = Some(anchor.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn picker_entries(state: &EditorState, anchor: &str) -> Option<Vec<MenuEntry>> {
    let mut entries = if anchor == "Pick_Skin2dBrushJoint" {
        brush::joint_entries(state)?
    } else if anchor == "Slot_Skin2dRig" {
        if current_rig_picker(state).is_none() { return Some(Vec::new()); }
        let mut values = vec![item("SkinRigPick_None", None, "Unassigned", "")];
        values.extend(state.asset_index.iter().filter_map(|asset| {
            if !SpriteRig2DAsset::is_asset_path(&asset.path) { return None; }
            let meta = identity(state, &asset.path)?;
            Some(item(format!("SkinRigPick_{}", meta.guid), None, &asset.name, ""))
        }));
        values
    } else if anchor == "Slot_RigSourceSprite" {
        state.asset_index.iter().filter_map(|asset| {
            if asset.is_dir || !crate::canvas_ops::image_asset(&asset.path) { return None; }
            let meta = crate::canvas_preview::asset_meta(&asset.path).filter(|meta| meta.importer == ImporterKind::Sprite)?;
            let mut slices = vec![item(format!("RigSourcePick_{}_0", meta.guid), None, "#0 Full Rect", "")];
            slices.extend(meta.sprite.slices.iter().take(16).map(|s| item(format!("RigSourcePick_{}_{}", meta.guid, s.id), None, format!("#{} {}", s.id, s.name), "")));
            if meta.sprite.slices.len() > 16 { slices.push(item(format!("RigSourceMore_{}", meta.guid), None, "More slices…", "")); }
            Some(submenu(format!("rig-source-{}", meta.guid), None, &asset.name, slices))
        }).collect()
    } else if let Some(guid) = anchor.strip_prefix("RigSourceMore_").and_then(|s| s.parse::<AssetGuid>().ok()) {
        let asset = state.asset_index.iter().filter_map(|a| crate::canvas_ops::image_asset(&a.path).then(|| crate::canvas_preview::asset_meta(&a.path)).flatten())
            .find(|m| m.importer == ImporterKind::Sprite && m.guid == guid)?;
        let mut rows = vec![item(format!("RigSourcePick_{guid}_0"), None, "#0 Full Rect", "")];
        rows.extend(asset.sprite.slices.iter().map(|s| item(format!("RigSourcePick_{guid}_{}", s.id), None, format!("#{} {}", s.id, s.name), "")));
        rows
    } else {
        if joint_picker_anchor(anchor) && current_joint_picker(state).is_none_or(|(owner, _)| owner != anchor) {
            return Some(Vec::new());
        }
        let asset = &state.skin2d.drafts.get(&current(state)?.0)?.as_ref().ok()?.history.value;
        let (prefix, joints): (String, &[me_asset::Joint2DDef]) = if let Some(id) = suffix(anchor, "Pick_RigJointParent_") {
            let row = asset.skeleton.joints.iter().position(|joint| joint.id == id)?;
            (format!("RigParentPick_{id}"), &asset.skeleton.joints[..row])
        } else if let Some(raw) = anchor.strip_prefix("Pick_VtxJoint_") {
            (format!("RigWeightPick_{raw}"), &asset.skeleton.joints)
        } else { return None };
        let mut values = vec![item(format!("{prefix}_0"), None, if anchor.starts_with("Pick_Rig") { "None (Root)" } else { "None" }, "")];
        values.extend(joints.iter().map(|j| item(format!("{prefix}_{}", j.id), None, format!("#{} {}", j.id, j.name), "")));
        values
    };
    let page = state.canvas_picker_page.min(entries.len().saturating_sub(1) / 12);
    let more = entries.len() > (page + 1) * 12;
    entries = entries.into_iter().skip(page * 12).take(12).collect();
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if more { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    Some(entries)
}

pub(crate) fn bind_source(state: &mut EditorState, guid: AssetGuid, slice_id: u32) {
    let result = SpriteAssetIndex::scan(&state.project_root).and_then(|index| {
        let src = index.resolve(Some(guid), "")?;
        let rect = src.meta.sprite.region(src.dimensions()?, slice_id)?;
        Ok((src.relative.clone(), [rect.rect_px[2], rect.rect_px[3]]))
    });
    let Some(doc) = draft_mut(state) else { return };
    match result {
        Ok((path, size)) => doc.edit(|asset| {
            let mesh = &mut asset.mesh;
            for vertex in &mut mesh.vertices {
                for axis in 0..2 { vertex.pos_px[axis] *= size[axis] as f32 / mesh.reference_size_px[axis].max(1) as f32; }
            }
            mesh.source_sprite_guid = guid;
            mesh.source_sprite_path = path;
            mesh.source_sprite_slice_id = slice_id;
            mesh.reference_size_px = size;
        }),
        Err(error) => doc.result = Some(Ok(error.to_string())),
    }
}

pub(crate) fn drop_rig(state: &mut EditorState, app: &mut App, entity: Entity, path: &Path) -> bool {
    if !SpriteRig2DAsset::is_asset_path(path) { return false; }
    if let Some(meta) = identity(state, path) {
        let mut skin = app.world.get::<SpriteSkin2D>(entity).cloned().unwrap_or_default();
        skin.shared_member = None;
        super::swap::cancel_draft(state);
        skin.rig_guid = Some(meta.guid);
        skin.rig_path = state.rel_path(path);
        set_skin(state, app, entity, Some(skin), "Bind Sprite Skin 2D Rig");
    } else { state.log("ERR", "Sprite Rig 2D sidecar is missing or invalid"); }
    true
}

pub(super) fn set_skin(state: &mut EditorState, app: &mut App, entity: Entity, skin: Option<SpriteSkin2D>, label: &str) {
    if state.selected == Some(entity) { state.skin2d.brush.cancel(); }
    if !crate::inspector_actions::components::blocked(state, app, entity).is_empty() { return; }
    let value = skin.as_ref().map(SerializedSpriteSkin2D::from);
    if app.world.get::<SpriteSkin2D>(entity).map(SerializedSpriteSkin2D::from) == value { return; }
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetSpriteSkin2D { entity_bits: entity.to_bits(), value }] }).is_some() {
        state.skin2d.invalidate();
        crate::timeline_2d_actions::refresh_diagnostics(state, app);
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if super::swap::command(name, state, app) { return true; }
    if brush::command(name, state, app) { return true; }
    if name == "ProjCreate_SpriteRig2D" { if !state.is_playing { create(state); } return true; }
    if name == "Fold_SpriteSkin2D" {
        if !state.canvas_fields_folded.remove(name) { state.canvas_fields_folded.insert("Fold_SpriteSkin2D"); }
        return true;
    }
    match name {
        "Chk_Skin2dShowBones" => state.skin2d.show_bones = !state.skin2d.show_bones,
        "Chk_Skin2dShowWire" => state.skin2d.show_wire = !state.skin2d.show_wire,
        "Btn_Skin2dLocateRig" | "Btn_Skin2dInspectRig" | "Btn_Skin2dRepairRig" => {
            if let Some(skin) = state.inspected_entity().and_then(|e| app.world.get::<SpriteSkin2D>(e))
                && let Some(guid) = skin.rig_guid
                && let Ok(index) = SpriteRigAssetIndex::scan(&state.project_root)
                && let Ok(src) = index.resolve(guid, &skin.rig_path)
            {
                if let Some(folder) = src.path.parent() { state.open_folder(folder.to_owned()); }
                state.open_dock_panel("project", "Project", &["console"]);
                crate::control_actions::inspect_asset(state, src.path.clone());
                state.focus_panel = if name == "Btn_Skin2dLocateRig" { FocusPanel::Project } else { FocusPanel::Inspector };
            } else { open_rig(state, app); }
        }
        "AddComp_SpriteSkin2D" | "RemoveComp_SpriteSkin2D" | "Chk_Skin2dEnabled" | "Slot_Skin2dRig" | "Btn_Skin2dAddSpriteRenderer" | "Btn_Skin2dSetSimpleMode" => {
            if state.is_playing { return true; }
            if let Some(e) = state.inspected_entity() {
                let skin = app.world.get::<SpriteSkin2D>(e).cloned();
                match name {
                    "AddComp_SpriteSkin2D" if skin.is_none() => set_skin(state, app, e, Some(SpriteSkin2D::default()), "Add Sprite Skin 2D"),
                    "RemoveComp_SpriteSkin2D" => set_skin(state, app, e, None, "Remove Sprite Skin 2D"),
                    "Chk_Skin2dEnabled" => if let Some(mut skin) = skin {
                        skin.enabled = !skin.enabled;
                        set_skin(state, app, e, Some(skin), "Toggle Sprite Skin 2D");
                    },
                    "Slot_Skin2dRig" => open_rig(state, app),
                    "Btn_Skin2dAddSpriteRenderer" => crate::inspector_2d_actions::add_component(state, app, e, "Sprite"),
                    "Btn_Skin2dSetSimpleMode" => if let Some(mut sprite) = app.world.get::<me_render::SpriteRenderer>(e).cloned() {
                        sprite.draw_mode = me_base::SpriteDrawMode::Simple;
                        crate::canvas_ops::edit_components(state, app, e, "Set Sprite Draw Mode to Simple", [me_scene::transaction::CanvasComponentEdit::Sprite(Some(sprite))]);
                    },
                    _ => {}
                }
            }
        }
        _ if name.starts_with("SkinRigPick_") => {
            if let Some((e, original)) = current_rig_picker(state)
                && app.world.get::<SpriteSkin2D>(e) == Some(original)
                && picker_entries(state, "Slot_Skin2dRig").is_some_and(|rows| rows.iter().any(|row| matches!(row, MenuEntry::Item { id, enabled: true, .. } if id == name))) {
                if name == "SkinRigPick_None" {
                    let mut skin = original.clone();
                    skin.rig_guid = None;
                    skin.rig_path.clear();
                    set_skin(state, app, e, Some(skin), "Clear Sprite Skin 2D Rig");
                } else if let Some(path) = state.asset_index.iter().filter(|a| SpriteRig2DAsset::is_asset_path(&a.path))
                    .find(|a| identity(state, &a.path).is_some_and(|meta| name.strip_prefix("SkinRigPick_").unwrap_or("") == meta.guid.to_string())).map(|a| a.path.clone())
                { drop_rig(state, app, e, &path); }
            }
        }
        _ if is_rig_command(name) => {
            if !state.is_playing { state.focus_panel = FocusPanel::Inspector; asset_command(name, state); }
        }
        _ => return false,
    }
    true
}

fn is_rig_command(name: &str) -> bool {
    ["Btn_Rig", "Chk_Rig", "Fold_Rig", "Slot_Rig", "Pick_Rig", "Input_Rig", "Pick_Vtx", "Input_Vtx", "RigParentPick_", "RigWeightPick_", "RigSourcePick_", "RigSourceMore_"].iter().any(|p| name.starts_with(p))
}

fn asset_command(name: &str, state: &mut EditorState) {
    if !selected(state) { return; }
    if let Some(anchor) = joint_choice_anchor(name)
        && current_joint_picker(state).is_none_or(|(owner, _)| owner != anchor)
    { return; }
    if name == "Btn_RigSave" { save(state); return; }
    if matches!(name, "Slot_RigSourceSprite") || name.starts_with("RigSourceMore_") || name.starts_with("Pick_Rig") || name.starts_with("Pick_Vtx") { open(state, name); return; }
    if let Some((guid, slice)) = name.strip_prefix("RigSourcePick_").and_then(|raw| raw.rsplit_once('_')) {
        if let (Ok(guid), Ok(slice)) = (guid.parse::<AssetGuid>(), slice.parse()) { bind_source(state, guid, slice); }
        return;
    }
    if let Some(field) = Field::parse(name) {
        if let Some(value) = draft_mut(state).and_then(|doc| field.value(doc)) {
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some(name.into());
            state.numeric_draft = value;
            state.canvas_replace_draft = true;
        }
        return;
    }
    let Some(doc) = draft_mut(state) else { return };
    match name {
        "Fold_RigSource" => doc.folds[0] = !doc.folds[0],
        "Fold_RigJoints" => doc.folds[1] = !doc.folds[1],
        "Fold_RigMesh" => doc.folds[2] = !doc.folds[2],
        "Btn_RigValidate" => { doc.result = Some(doc.history.value.validate().map(|()| "Rig is valid".into())); doc.reveal_error(); }
        "Btn_RigNormalizeWeights" => doc.try_edit(|rig| rig.normalize_weights()),
        "Btn_RigResetQuadMesh" => {
            let cells = doc.cells;
            doc.edit(|rig| reset_grid(rig, cells));
        }
        "Btn_RigAddJoint" => {
            let id = doc.history.value.skeleton.next_joint_id;
            let mut name = format!("Joint {id}");
            while doc.history.value.skeleton.joints.iter().any(|joint| joint.name.trim() == name) { name.push('_'); }
            doc.try_edit(|rig| rig.skeleton.add_joint(name, None, JointPose2D::default()).map(|_| ()));
        }
        "Chk_RigInvalidOnly" => { doc.invalid_only = !doc.invalid_only; doc.page = 0; }
        "Btn_RigMeshPrevPage" => doc.page = doc.page.saturating_sub(1),
        "Btn_RigMeshNextPage" => doc.page = (doc.page + 1).min(doc.pages().saturating_sub(1)),
        _ if let Some(id) = suffix(name, "Btn_RigDelJoint_") => doc.try_edit(|rig| {
            let children = rig.skeleton.joints.iter().filter(|j| j.parent_id == Some(id)).count();
            let weights = rig.mesh.vertices.iter().flat_map(|v| &v.influences).filter(|w| w.joint_id == id && w.weight != 0.0).count();
            if children != 0 || weights != 0 {
                let reason = format!("Joint #{id} has {children} child references and {weights} weight slots. Rebind or clear them first.");
                return Err(SpriteRigError::RigInvalid { joint_id: Some(id), vertex_index: None, reason });
            }
            rig.remove_joint(id)
        }),
        _ if let Some([joint, parent]) = parts(name, "RigParentPick_") => doc.edit(|rig| {
            if let Some(index) = rig.skeleton.joints.iter().position(|j| j.id == joint)
                && (parent == 0 || rig.skeleton.joints[..index].iter().any(|j| j.id == parent))
            { rig.skeleton.joints[index].parent_id = (parent != 0).then_some(parent); }
        }),
        _ if let Some([vertex, slot, joint]) = parts(name, "RigWeightPick_") => doc.edit(|rig| {
            if (joint == 0 || rig.skeleton.joints.iter().any(|j| j.id == joint))
                && let Some(influence) = rig.mesh.vertices.get_mut(vertex as usize).and_then(|v| v.influences.get_mut(slot as usize))
            { if joint == 0 { *influence = BoneWeight2D::default(); } else { influence.joint_id = joint; } }
        }),
        _ => {}
    }
    state.skin2d.reveal = issue_row(doc);
}

fn issue_row(doc: &Draft) -> Option<String> {
    let error = doc.result.as_ref()?.as_ref().err()?;
    error.vertex_index().map(|id| format!("RigVertex_{id}")).or_else(|| error.joint_id().map(|id| format!("RigJoint_{id}")))
}

pub(crate) fn tab(state: &mut EditorState, app: &mut App, reverse: bool) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.open_menu != OpenMenu::None { return false; }
    let Some(current) = state.numeric_field.as_deref() else { return false };
    let timeline = current.starts_with("Input_Tl2dBone");
    let brush = current.starts_with("Input_Skin2dBrush");
    if !timeline && !brush && Field::parse(current).is_none() { return false; }
    let next = {
        let fields = state.skin2d.tab_fields.borrow();
        let fields: Vec<_> = fields.iter().filter(|(id, _)| id.starts_with("Input_Tl2dBone") == timeline && id.starts_with("Input_Skin2dBrush") == brush).collect();
        let Some(index) = fields.iter().position(|(id, _)| id == current) else { return false };
        fields[(index + if reverse { fields.len() - 1 } else { 1 }) % fields.len()].clone()
    };
    crate::inspector_2d_actions::commit_field(state, app);
    if timeline { crate::timeline_2d_actions::command(&next.0, state, app); }
    else {
        if let Some(body) = state.skin2d.tab_body.get() {
            let rect = next.1;
            let delta = if rect.y < body.y { rect.y - body.y } else { (rect.y + rect.height - body.y - body.height).max(0.0) };
            state.insp_scroll = (state.insp_scroll + delta).max(0.0);
        }
        if brush { self::brush::command(&next.0, state, app); }
        else { asset_command(&next.0, state); }
    }
    true
}

pub(super) fn suffix(name: &str, prefix: &str) -> Option<u32> { name.strip_prefix(prefix)?.parse().ok() }

fn parts<const N: usize>(name: &str, prefix: &str) -> Option<[u32; N]> {
    name.strip_prefix(prefix)?.split('_').map(str::parse).collect::<Result<Vec<_>, _>>().ok()?.try_into().ok()
}

#[derive(Clone, Copy)]
enum Field { Name(u32), Pose(u32, usize), Pos(u32, usize), Weight(u32, u32), Cells(usize) }

impl Field {
    fn parse(s: &str) -> Option<Self> {
        if let Some(id) = suffix(s, "Input_RigJointName_") { return Some(Self::Name(id)); }
        if let Some([v, k]) = parts(s, "Input_VtxWeight_") { return Some(Self::Weight(v, k)); }
        for (n, name) in ["PosX", "PosY", "Rot", "ScaleX", "ScaleY"].into_iter().enumerate() {
            if let Some(id) = suffix(s, &format!("Input_RigBind{name}_")) { return Some(Self::Pose(id, n)); }
        }
        for (n, axis) in ["X", "Y"].into_iter().enumerate() {
            if let Some(id) = suffix(s, &format!("Input_VtxPos{axis}_")) { return Some(Self::Pos(id, n)); }
            if s == format!("Input_RigGrid{axis}") { return Some(Self::Cells(n)); }
        }
        None
    }

    fn value(self, doc: &Draft) -> Option<String> {
        let rig = &doc.history.value;
        let joint = |id| rig.skeleton.joints.iter().find(|joint| joint.id == id);
        Some(match self {
            Self::Name(id) => joint(id)?.name.clone(),
            Self::Pose(id, channel) => pose_values(joint(id)?.bind_pose)[channel].to_string(),
            Self::Pos(v, axis) => rig.mesh.vertices.get(v as usize)?.pos_px[axis].to_string(),
            Self::Weight(v, slot) => rig.mesh.vertices.get(v as usize)?.influences.get(slot as usize)?.weight.to_string(),
            Self::Cells(axis) => doc.cells[axis].to_string(),
        })
    }
}

pub(crate) fn commit_field(state: &mut EditorState, name: &str) -> bool {
    if brush::commit_field(state, name) { return true; }
    let Some(field) = Field::parse(name) else { return false };
    let input = state.numeric_draft.trim().to_owned();
    if state.is_playing { return true; }
    let Some(doc) = draft_mut(state) else { return true };
    if let Field::Cells(axis) = field {
        if let Ok(n) = input.parse::<u32>() { doc.cells[axis] = n.clamp(1, 63); }
    } else if let Field::Name(id) = field {
        doc.edit(|rig| if let Some(j) = rig.skeleton.joints.iter_mut().find(|j| j.id == id) { j.name = input; });
    } else if let Ok(value) = input.parse::<f32>() {
        doc.edit(|rig| match field {
            Field::Pose(id, n) => if let Some(j) = rig.skeleton.joints.iter_mut().find(|j| j.id == id) {
                let mut v = pose_values(j.bind_pose);
                v[n] = value;
                j.bind_pose = JointPose2D { translation: [v[0], v[1]], rotation_deg: v[2], scale: [v[3], v[4]] };
            },
            Field::Pos(v, axis) => if let Some(v) = rig.mesh.vertices.get_mut(v as usize) { v.pos_px[axis] = value; },
            Field::Weight(v, slot) => if let Some(w) = rig.mesh.vertices.get_mut(v as usize).and_then(|v| v.influences.get_mut(slot as usize)) { w.weight = value; },
            _ => {}
        });
    }
    true
}

fn reset_grid(rig: &mut SpriteRig2DAsset, [cols, rows]: [u32; 2]) {
    let Some(root) = rig.skeleton.joints.first().map(|j| j.id) else { return };
    let [w, h] = rig.mesh.reference_size_px;
    let mut influences = [BoneWeight2D::default(); 4];
    influences[0] = BoneWeight2D { joint_id: root, weight: 1.0 };
    rig.mesh.vertices = (0..=rows).flat_map(|y| (0..=cols).map(move |x| SkinVertex2D {
        pos_px: [x as f32 / cols as f32 * w as f32, y as f32 / rows as f32 * h as f32], uv_norm: None, influences,
    })).collect();
    rig.mesh.indices = (0..rows).flat_map(|y| (0..cols).flat_map(move |x| {
        let a = (y * (cols + 1) + x) as u16;
        let b = a + cols as u16 + 1;
        [a, b, b + 1, a, b + 1, a + 1]
    })).collect();
}

pub(crate) fn refresh(state: &mut EditorState, app: &mut App) { super::refresh_rigs(state, app); }

pub(super) fn resolved<'a>(app: &'a App, skin: &SpriteSkin2D) -> Option<Result<&'a std::sync::Arc<me_render::sprite_skin::ResolvedSpriteRig2D>, SpriteRigError>> {
    Some(app.world.get_resource::<SpriteRigAssets2D>()?.resolve(skin))
}
