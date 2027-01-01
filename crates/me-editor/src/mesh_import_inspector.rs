//! Mesh import compression `.meta` Inspector section for `.glb` / `.gltf` assets.

use crate::insp_widgets::{component_header, section_body};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_asset::{AssetMeta, ImporterKind, MeshCompression, MeshImportSettings, MeshPlatformTarget};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const LEVELS: [(MeshCompression, &str); 4] = [
    (MeshCompression::Off, "Off"),
    (MeshCompression::Low, "Low"),
    (MeshCompression::Medium, "Medium"),
    (MeshCompression::High, "High"),
];

const PLATFORMS: [(MeshPlatformTarget, &str, &str); 4] = [
    (MeshPlatformTarget::Desktop, "Desktop", "Desktop"),
    (MeshPlatformTarget::Web, "Web", "Web"),
    (MeshPlatformTarget::Android, "Android", "Android"),
    (MeshPlatformTarget::Ios, "Ios", "iOS"),
];

thread_local! {
    static DRAFTS: RefCell<HashMap<PathBuf, MeshImportSettings>> = RefCell::new(HashMap::new());
}

pub(crate) fn load_settings(path: &Path) -> MeshImportSettings {
    AssetMeta::read(path, "", ImporterKind::GltfMesh)
        .ok()
        .and_then(|meta| meta.mesh)
        .unwrap_or_default()
}

pub(crate) fn current_draft(path: &Path) -> MeshImportSettings {
    DRAFTS.with(|drafts| {
        drafts.borrow().get(path).copied().unwrap_or_else(|| load_settings(path))
    })
}

pub(crate) fn set_draft_for_path(path: &Path, settings: MeshImportSettings) {
    DRAFTS.with(|drafts| {
        drafts.borrow_mut().insert(path.to_path_buf(), settings);
    });
}

pub(crate) fn clear_draft_for_path(path: &Path) {
    DRAFTS.with(|drafts| {
        drafts.borrow_mut().remove(path);
    });
}

fn has_dirty_draft(path: &Path) -> bool {
    DRAFTS.with(|drafts| drafts.borrow().get(path).is_some_and(|draft| *draft != load_settings(path)))
}

/// Writes mesh compression settings to the asset's `.meta` sidecar while preserving its GUID.
pub(crate) fn apply_for_path(path: &Path, draft: MeshImportSettings) -> Result<AssetMeta, String> {
    let rel = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut meta = match AssetMeta::read(path, &rel, ImporterKind::GltfMesh) {
        Ok(existing) => existing,
        Err(_) => AssetMeta::load_or_create(path, &rel, ImporterKind::GltfMesh).map_err(|e| e.to_string())?,
    };
    meta.mesh = if draft.is_default() { None } else { Some(draft) };
    meta.write(path).map_err(|e| e.to_string())?;
    clear_draft_for_path(path);
    Ok(meta)
}

fn level_from_index(idx: &str) -> Option<MeshCompression> {
    match idx {
        "0" => Some(MeshCompression::Off),
        "1" => Some(MeshCompression::Low),
        "2" => Some(MeshCompression::Medium),
        "3" => Some(MeshCompression::High),
        _ => None,
    }
}

fn set_override(settings: &mut MeshImportSettings, platform: MeshPlatformTarget, value: Option<MeshCompression>) {
    match platform {
        MeshPlatformTarget::Desktop => settings.platform_overrides.desktop = value,
        MeshPlatformTarget::Web => settings.platform_overrides.web = value,
        MeshPlatformTarget::Android => settings.platform_overrides.android = value,
        MeshPlatformTarget::Ios => settings.platform_overrides.ios = value,
    }
}

fn get_override(settings: &MeshImportSettings, platform: MeshPlatformTarget) -> Option<MeshCompression> {
    match platform {
        MeshPlatformTarget::Desktop => settings.platform_overrides.desktop,
        MeshPlatformTarget::Web => settings.platform_overrides.web,
        MeshPlatformTarget::Android => settings.platform_overrides.android,
        MeshPlatformTarget::Ios => settings.platform_overrides.ios,
    }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, path: &Path, width: f32) {
    let open = !state.canvas_fields_folded.contains("Fold_MeshImport");
    component_header(tree, state, parent, "Fold_MeshImport", Some((ic::BOX, pk::IC_MODEL)), "Mesh Compression", open, None);
    if !open { return; }
    let sec = section_body(tree, "MeshImportBody");
    tree.add_child(parent, sec);
    let draft = current_draft(path);
    let dirty = has_dirty_draft(path);

    let title = kit::text(tree, "MeshImpBaseTitle", "Default Compression", 11.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(sec, title);
    let base_row = kit::row(tree, "MeshImpBaseRow", 24.0, 3.0, [0.0; 2]);
    tree.add_child(sec, base_row);
    for (idx, (level, label)) in LEVELS.into_iter().enumerate() {
        let active = draft.compression == level;
        let btn = kit::text_btn(tree, state, &format!("MeshImp_Base_{idx}"), None, label, false, 22.0, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(base_row, btn);
    }

    let compact = width < 260.0;
    for (target, key, label) in PLATFORMS {
        let current = get_override(&draft, target);
        let title = kit::text(tree, format!("MeshImp_{key}_Title"), &format!("{label} Override"), 10.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(sec, title);
        let row = kit::row(tree, format!("MeshImp_{key}_Row"), 22.0, 2.0, [0.0; 2]);
        tree.add_child(sec, row);
        let inh_active = current.is_none();
        let inh_label = if compact { "Inh" } else { "Inherit" };
        let inh = kit::text_btn(tree, state, &format!("MeshImp_{key}_None"), None, inh_label, false, 20.0, true, inh_active, if inh_active { pk::PINK } else { pk::TEXT });
        tree.add_child(row, inh);
        for (idx, (level, l_label)) in LEVELS.into_iter().enumerate() {
            let active = current == Some(level);
            let txt = if compact { &l_label[..1] } else { l_label };
            let btn = kit::text_btn(tree, state, &format!("MeshImp_{key}_{idx}"), None, txt, false, 20.0, true, active, if active { pk::PINK } else { pk::TEXT });
            tree.add_child(row, btn);
        }
    }

    let actions = kit::row(tree, "MeshImpActions", 26.0, 6.0, [0.0; 2]);
    tree.add_child(sec, actions);
    let apply_color = if dirty { pk::PINK } else { pk::MUTED };
    let apply = kit::text_btn(tree, state, "Btn_MeshImpApply", None, "Apply", false, 22.0, true, dirty, apply_color);
    let revert = kit::text_btn(tree, state, "Btn_MeshImpRevert", None, "Revert", false, 22.0, true, false, if dirty { pk::TEXT } else { pk::MUTED });
    tree.add_child(actions, apply);
    tree.add_child(actions, revert);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut me_app::App) -> bool {
    if name == "Fold_MeshImport" {
        if !state.canvas_fields_folded.remove("Fold_MeshImport") {
            state.canvas_fields_folded.insert("Fold_MeshImport");
        }
        return true;
    }
    if !name.starts_with("MeshImp_") && !matches!(name, "Btn_MeshImpApply" | "Btn_MeshImpRevert") {
        return false;
    }
    let Some(path) = state.selected_asset.clone() else { return true; };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") { return true; }

    if name == "Btn_MeshImpRevert" {
        clear_draft_for_path(&path);
        state.status_message = "Reverted mesh import settings".into();
        return true;
    }
    if name == "Btn_MeshImpApply" {
        let draft = current_draft(&path);
        let meta_path = AssetMeta::sidecar_path(&path);
        let before_bytes = std::fs::read(&meta_path).ok();
        match apply_for_path(&path, draft) {
            Ok(_) => {
                if let Some(before) = before_bytes
                    && let Ok(after) = std::fs::read(&meta_path)
                {
                    let rel = state.asset_rel(&meta_path);
                    crate::unified_history::record_asset_meta_edit(state, app, &rel, meta_path, before, after);
                }
                state.status_message = "Saved mesh compression settings to .meta".into();
            }
            Err(err) => state.status_message = format!("Failed to save mesh .meta: {err}"),
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("MeshImp_Base_")
        && let Some(level) = level_from_index(idx)
    {
        let mut draft = current_draft(&path);
        draft.compression = level;
        set_draft_for_path(&path, draft);
        return true;
    }
    if let Some(rest) = name.strip_prefix("MeshImp_")
        && let Some((plat_key, val)) = rest.split_once('_')
        && let Some((target, _, _)) = PLATFORMS.into_iter().find(|(_, k, _)| *k == plat_key)
    {
        let override_val = if val == "None" { None } else { level_from_index(val) };
        if val == "None" || override_val.is_some() {
            let mut draft = current_draft(&path);
            set_override(&mut draft, target, override_val);
            set_draft_for_path(&path, draft);
            return true;
        }
    }
    false
}
