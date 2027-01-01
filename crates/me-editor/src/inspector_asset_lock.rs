use crate::inspector_components::static_preview;
use crate::state::{EditorState, FocusPanel};
use crate::{kit, theme_ext::pk};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{fs::File, path::{Path, PathBuf}};

const LIVE_ASSET: &str = "This asset editor does not support locking";
const NO_ASSET: &str = "The selected asset is no longer available";

pub(crate) struct LockedAsset {
    pub(crate) path: PathBuf,
    project: PathBuf,
    file: File,
}

impl LockedAsset {
    pub(crate) fn available_path<'a>(&'a self, state: &EditorState) -> Option<&'a Path> {
        if self.project != state.project_root {
            return None;
        }
        let current = open_asset(state, &self.path)?;
        me_project::same_open_file(&self.file, &current)
            .ok()?
            .then_some(self.path.as_path())
    }
}

fn open_asset(state: &EditorState, path: &Path) -> Option<File> {
    path.strip_prefix(&state.assets_root).ok()?;
    let relative = path.strip_prefix(&state.project_root).ok()?;
    let root = state.project_root.canonicalize().ok()?;
    let actual = me_project::contained_file(&root, relative, "AssetMissing").ok()?;
    // Compare the resolved path to the intended project path before following it.
    if actual != root.join(relative) {
        return None;
    }
    me_project::open_plain_file(path, false, false).ok()
}

pub(crate) fn selected_preview(state: &EditorState) -> Option<&Path> {
    (!state.inspector_locked
        && state.code.debugger.paused.is_none()
        && (matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::SpriteAssetInspector | FocusPanel::SpriteEditor)
            || state.anim2d.read_only && state.selected.is_none()))
        .then(|| state.selected_asset.as_deref())
        .flatten()
}

fn asset_kind(path: &Path) -> Option<&'static str> {
    if crate::canvas_ops::image_asset(path) {
        return Some("Texture");
    }
    if me_asset::is_font_asset(path) { return Some("Font"); }
    if crate::inspector_skinned_3d::is_model(path) {
        return Some("glTF model");
    }
    if crate::state::audio::is_audio(path) { return Some("Audio clip"); }
    if crate::render_texture_actions::is_asset(path) { return Some("Render Texture"); }
    if crate::localization_actions::is_table(path) { return Some("Localization Table"); }
    if crate::sprite_atlas_ui::is_atlas(path) { return Some("Sprite Atlas"); }
    if crate::rule_tile_actions::is_asset(path) || crate::rule_tile_variant::is_asset(path) { return Some("Rule Tile"); }
    if crate::inspector_panel::tile_inspector_actions::is_tile_path(path) { return Some("Tile"); }
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.ends_with(".mscene.ron") || name.ends_with(".mscene") || name.ends_with(".mscene.bin") {
        Some("MEngine scene")
    } else if name.ends_with(".mat.ron") || name.ends_with(".mmat.ron") || name.ends_with(".mmat") {
        Some("Material")
    } else if name.ends_with(".wgsl") || name.ends_with(".mgraph.ron") {
        Some("Shader")
    } else if name.ends_with(".js") || name.ends_with(".ts") {
        Some("Script")
    } else if name.ends_with(".inputactions.ron") {
        None
    } else if name.ends_with(".data.ron") || name.ends_with(".mdata.ron") || name.ends_with(".ron") {
        Some("Data asset")
    } else {
        None
    }
}

pub(crate) fn disabled_reason(state: &EditorState) -> Option<&'static str> {
    if state.inspector_locked {
        return None;
    }
    let dirty_audio = state.audio.draft.as_ref().is_some_and(|draft| draft.dirty());
    let dirty_atlas = state.sprite_atlas.as_ref().is_some_and(|draft| draft.dirty());
    let dirty_rule = state.rule_tile.author_dirty();
    let dirty_tile = state.tile_asset_draft.dirty();
    if state.audio.deferred.is_some()
        || dirty_audio
        || dirty_atlas
        || dirty_rule
        || dirty_tile
        || state.pending_sprite_leave.is_some()
        || state.sprite_import.as_ref().is_some_and(|draft| draft.dirty())
        || state.font_import.dirty_under(&state.assets_root)
        || crate::state::input_actions_editor::inspector_selected(state)
        || selected_preview(state).is_some_and(|path| asset_kind(path).is_none())
    {
        Some(LIVE_ASSET)
    } else {
        None
    }
}

pub(crate) fn target(state: &EditorState) -> Result<Option<LockedAsset>, &'static str> {
    if let Some(reason) = disabled_reason(state) {
        return Err(reason);
    }
    let Some(path) = selected_preview(state) else { return Ok(None) };
    let file = open_asset(state, path).ok_or(NO_ASSET)?;
    if !matches!(me_project::same_open_file(&file, &file), Ok(true)) {
        return Err(NO_ASSET);
    }
    Ok(Some(LockedAsset { path: path.to_owned(), project: state.project_root.clone(), file }))
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, asset: &LockedAsset, w: f32, h: f32) -> UiNodeId {
    let outer = tree.spawn("LockedAssetInspector", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true,
        fill_color: pk::SIDE, flex_shrink: 0.0, ..Default::default()
    });
    let name = asset.path.file_name().unwrap_or_default().to_string_lossy();
    let header = kit::row(tree, "LockedAssetHeader", 42.0, 8.0, [14.0, 14.0]);
    let title = kit::text_grow(tree, "LockedAssetName", &name, 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, title);
    tree.add_child(outer, header);

    let path = asset.available_path(state);
    let status = if path.is_some() {
        let kind = asset_kind(&asset.path).unwrap_or("Asset");
        format!("{kind} · Locked preview")
    } else {
        "Asset moved, removed or replaced. Unlock to inspect another selection.".into()
    };
    let info = kit::row(tree, "LockedAssetInfo", 25.0, 8.0, [14.0, 14.0]);
    let label = kit::text_grow(tree, "LockedAssetStatus", &status, 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(info, label);
    tree.add_child(outer, info);
    let info = kit::row(tree, "LockedAssetPathRow", 25.0, 8.0, [14.0, 14.0]);
    let label = kit::text_grow(tree, "LockedAssetPath", &state.asset_rel(&asset.path), 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(info, label);
    tree.add_child(outer, info);

    if let Some(path) = path {
        if crate::inspector_skinned_3d::is_model(path) {
            let meta = crate::inspector_skinned_3d::metadata(state, path);
            let preview = crate::mesh_inspector::PreviewDrawerLayout::new(state, w, h - 92.0, true);
            crate::mesh_inspector::attach_dual_preview_drawer(tree, outer, state, meta.as_ref(), preview);
        } else if crate::project_panel::thumbnails::supports_inspector(path) {
            static_preview::attach(tree, outer, state, path, w, h - 92.0);
        }
    }
    outer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{control_actions::handle_unity_command, inspector_panel::build_inspector};
    use me_app::App;
    use me_project::StagingDir;
    use std::fs;

    fn stage() -> (StagingDir, EditorState) {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
        fs::create_dir_all(&artifacts).unwrap();
        let temp = StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
        let assets = temp.path().join("assets");
        fs::create_dir(&assets).unwrap();
        let mut state = EditorState::for_project(temp.path().to_owned(), assets);
        state.focus_panel = FocusPanel::Project;
        (temp, state)
    }

    fn lock(state: &mut EditorState, app: &mut App) {
        assert!(handle_unity_command("InspLockBtn", state, app, None));
    }

    fn has(tree: &UiTree, name: &str) -> bool {
        tree.iter().any(|(_, node)| node.name == name)
    }

    #[test]
    fn asset_inspector_lock_keeps_material_preview_across_selections_and_unlocks() {
        let (_temp, mut state) = stage();
        let mut app = App::new();
        state.create_asset_file("material");
        let material = state.selected_asset.clone().unwrap();
        let scene = state.assets_root.join("Other.mscene.ron");
        fs::write(&scene, "scene contents").unwrap();
        lock(&mut state, &mut app);
        state.selected_asset = Some(scene.clone());
        state.selected = Some(app.world.spawn_empty().id());
        for focus in [FocusPanel::Project, FocusPanel::Hierarchy, FocusPanel::Inspector] {
            state.focus_panel = focus;
            assert!(state.inspected_entity().is_none());
            let mut tree = UiTree::new();
            build_inspector(&mut tree, &app, &state, 260.0, 440.0);
            assert!(has(&tree, "LockedAssetInspector"));
            assert!(!has(&tree, "AssetOpenSelectedBtn"));
            assert!(!has(&tree, "InspActiveToggle"));
            assert!(has(&tree, crate::inspector_components::static_preview::GRIP));
            assert!(tree.iter().any(|(_, node)| matches!(&node.kind,
                WidgetKind::ViewportSlot { title, .. } if Path::new(title) == material)));
        }
        state.focus_panel = FocusPanel::Project;
        lock(&mut state, &mut app);
        let mut tree = UiTree::new();
        build_inspector(&mut tree, &app, &state, 260.0, 440.0);
        assert!(has(&tree, "AssetOpenSelectedBtn"));
        assert!(!has(&tree, "LockedAssetInspector"));
        assert_eq!(fs::read_to_string(scene).unwrap(), "scene contents");
    }

    #[test]
    fn asset_inspector_lock_tracks_native_rename_and_rejects_same_name_replacement() {
        let (_temp, mut state) = stage();
        let mut app = App::new();
        state.create_asset_file("material");
        let original = state.selected_asset.clone().unwrap();
        lock(&mut state, &mut app);
        state.begin_rename_selected_asset();
        state.asset_rename_draft = "Renamed.mat.ron".into();
        assert!(state.commit_asset_rename());
        let renamed = original.with_file_name("Renamed.mat.ron");
        let asset = state.locked_asset.as_ref().unwrap();
        assert_eq!(asset.available_path(&state), Some(renamed.as_path()));
        fs::rename(&renamed, renamed.with_file_name("MovedOutsideEditor.mat.ron")).unwrap();
        assert_eq!(asset.available_path(&state), None);
        fs::write(&renamed, "replacement").unwrap();
        assert_eq!(asset.available_path(&state), None);
        let mut tree = UiTree::new();
        build_inspector(&mut tree, &app, &state, 260.0, 440.0);
        assert!(has(&tree, "LockedAssetInspector"));
        assert!(!has(&tree, "AssetInspectorPreview"));
        assert_eq!(fs::read_to_string(renamed).unwrap(), "replacement");
    }

    #[test]
    fn asset_inspector_lock_model_preview_and_edit_targets_are_independent() {
        let (_temp, mut state) = stage();
        let mut app = App::new();
        let pinned = state.assets_root.join("First.glb");
        let other = state.assets_root.join("Other.glb");
        fs::write(&pinned, []).unwrap();
        fs::write(&other, []).unwrap();
        state.selected_asset = Some(pinned.clone());
        lock(&mut state, &mut app);
        state.selected_asset = Some(other.clone());
        assert_eq!(crate::inspector_skinned_3d::preview_model(&state), Some(pinned.as_path()));
        assert_eq!(crate::inspector_skinned_3d::selected_model(&state), None);
        lock(&mut state, &mut app);
        assert_eq!(crate::inspector_skinned_3d::preview_model(&state), Some(other.as_path()));
        assert!(state.locked_asset.is_none());
    }

    #[test]
    fn asset_inspector_lock_pins_texture_preview_and_never_hides_dirty_import_settings() {
        let (_temp, mut state) = stage();
        let mut app = App::new();
        let texture = state.assets_root.join("Image.png");
        image::RgbaImage::from_pixel(8, 6, image::Rgba([41, 113, 17, 255])).save(&texture).unwrap();
        state.selected_asset = Some(texture.clone());
        lock(&mut state, &mut app);
        assert!(state.inspector_locked);
        state.selected_asset = Some(state.assets_root.join("Other.png"));
        let mut tree = UiTree::new();
        build_inspector(&mut tree, &app, &state, 260.0, 440.0);
        assert!(has(&tree, "LockedAssetInspector"));
        assert!(!has(&tree, "SpriteImportApplyBtn"));
        assert!(tree.iter().any(|(_, node)| matches!(&node.kind,
            WidgetKind::ViewportSlot { title, .. } if Path::new(title) == texture)));
        lock(&mut state, &mut app);
        state.selected_asset = Some(texture);
        state.numeric_draft = "217".into();
        assert!(crate::sprite_importer::commit_field(&mut state, "ImportPpu"));
        assert!(state.sprite_import.as_ref().unwrap().dirty());
        lock(&mut state, &mut app);
        assert!(!state.inspector_locked);
        assert_eq!(state.sprite_import.as_ref().unwrap().settings.pixels_per_unit, 217.0);
    }

    #[test]
    fn asset_inspector_lock_rejects_specialized_editors_and_resets_for_new_project() {
        let (_temp, mut state) = stage();
        let mut app = App::new();
        state.selected = Some(app.world.spawn_empty().id());
        // Clean audio & atlas editors are lockable now; Input Actions remains blocked.
        for name in ["Clip.wav", "Atlas.spriteatlas.ron"] {
            let path = state.assets_root.join(name);
            fs::write(&path, []).unwrap();
            state.selected_asset = Some(path.clone());
            lock(&mut state, &mut app);
            assert!(state.inspector_locked, "{name} should be lockable when clean");
            lock(&mut state, &mut app);
        }
        let blocked = state.assets_root.join("Data.inputactions.ron");
        fs::write(&blocked, []).unwrap();
        state.selected_asset = Some(blocked.clone());
        lock(&mut state, &mut app);
        assert!(!state.inspector_locked);
        assert!(state.locked_asset.is_none());
        assert_eq!(state.selected_asset.as_ref(), Some(&blocked));
        assert_eq!(state.status_message, LIVE_ASSET);
        state.create_asset_file("material");
        lock(&mut state, &mut app);
        let (_other_temp, other) = stage();
        assert!(state.locked_asset.as_ref().unwrap().available_path(&other).is_none());
        assert!(!other.inspector_locked);
        assert!(other.locked_asset.is_none());
    }
}
