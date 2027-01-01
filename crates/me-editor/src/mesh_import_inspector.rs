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
use std::time::{Duration, Instant, SystemTime};
#[cfg(test)]
use std::cell::Cell;

const META_TTL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

struct CachedMeta {
    stamp: Option<FileStamp>,
    checked_at: Instant,
    revision: u64,
    settings: MeshImportSettings,
}

#[derive(Default)]
struct MeshImportCache {
    project_root: Option<PathBuf>,
    drafts: HashMap<PathBuf, MeshImportSettings>,
    meta: HashMap<PathBuf, CachedMeta>,
}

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
    static CACHE: RefCell<MeshImportCache> = RefCell::new(MeshImportCache::default());
    #[cfg(test)]
    static META_DISK_READS: Cell<usize> = const { Cell::new(0) };
}

fn read_stamp(path: &Path) -> Option<FileStamp> {
    let sidecar = AssetMeta::sidecar_path(path);
    let md = std::fs::metadata(sidecar).ok()?;
    Some(FileStamp { len: md.len(), modified: md.modified().ok() })
}

fn sync_project_context(state: &EditorState) {
    CACHE.with(|cache| {
        let mut c = cache.borrow_mut();
        if c.project_root.as_deref() != Some(state.project_root.as_path()) {
            c.drafts.clear();
            c.meta.clear();
            c.project_root = Some(state.project_root.clone());
        }
    });
}

fn cached_settings(path: &Path, revision: u64) -> MeshImportSettings {
    let within_ttl = CACHE.with(|cache| {
        cache.borrow().meta.get(path).filter(|e| e.revision == revision && e.checked_at.elapsed() < META_TTL).map(|e| e.settings)
    });
    if let Some(settings) = within_ttl {
        return settings;
    }
    let stamp = read_stamp(path);
    if let Some(settings) = CACHE.with(|cache| {
        let mut c = cache.borrow_mut();
        let entry = c.meta.get_mut(path)?;
        if entry.revision == revision && entry.stamp == stamp {
            entry.checked_at = Instant::now();
            return Some(entry.settings);
        }
        None
    }) {
        return settings;
    }
    #[cfg(test)]
    META_DISK_READS.with(|c| c.set(c.get() + 1));
    let settings = AssetMeta::read(path, "", ImporterKind::GltfMesh)
        .ok()
        .and_then(|meta| meta.mesh)
        .unwrap_or_default();
    CACHE.with(|cache| {
        cache.borrow_mut().meta.insert(path.to_path_buf(), CachedMeta {
            stamp,
            checked_at: Instant::now(),
            revision,
            settings,
        });
    });
    settings
}

#[cfg(test)]
pub(crate) fn load_settings(path: &Path) -> MeshImportSettings {
    CACHE.with(|cache| cache.borrow_mut().meta.remove(path));
    cached_settings(path, 0)
}

pub(crate) fn current_draft(path: &Path) -> MeshImportSettings {
    CACHE.with(|cache| cache.borrow().drafts.get(path).copied())
        .unwrap_or_else(|| cached_settings(path, 0))
}

pub(crate) fn set_draft_for_path(path: &Path, settings: MeshImportSettings) {
    CACHE.with(|cache| {
        cache.borrow_mut().drafts.insert(path.to_path_buf(), settings);
    });
}

pub(crate) fn clear_draft_for_path(path: &Path) {
    CACHE.with(|cache| {
        cache.borrow_mut().drafts.remove(path);
    });
}

fn invalidate_meta_for_path(path: &Path) {
    CACHE.with(|cache| {
        cache.borrow_mut().meta.remove(path);
    });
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
    invalidate_meta_for_path(path);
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
    sync_project_context(state);
    let open = !state.canvas_fields_folded.contains("Fold_MeshImport");
    component_header(tree, state, parent, "Fold_MeshImport", Some((ic::BOX, pk::IC_MODEL)), "Mesh Compression", open, None);
    if !open { return; }
    let sec = section_body(tree, "MeshImportBody");
    tree.add_child(parent, sec);
    let saved = cached_settings(path, state.asset_index_revision);
    let draft = CACHE.with(|cache| cache.borrow().drafts.get(path).copied()).unwrap_or(saved);
    let dirty = draft != saved;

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

    let actions = kit::row(tree, "MeshImpActions", 26.0, 4.0, [0.0; 2]);
    tree.add_child(sec, actions);
    let apply_color = if dirty { pk::PINK } else { pk::MUTED };
    let apply = kit::text_btn(tree, state, "Btn_MeshImpApply", None, "Apply", false, 22.0, true, dirty, apply_color);
    let revert = kit::text_btn(tree, state, "Btn_MeshImpRevert", None, "Revert", false, 22.0, true, false, if dirty { pk::TEXT } else { pk::MUTED });
    let reimport = kit::text_btn(tree, state, "MeshImportReimportBtn", None, "Reimport", false, 22.0, true, false, pk::TEXT);
    tree.add_child(actions, apply);
    tree.add_child(actions, revert);
    tree.add_child(actions, reimport);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut me_app::App) -> bool {
    sync_project_context(state);
    if name == "Fold_MeshImport" {
        if !state.canvas_fields_folded.remove("Fold_MeshImport") {
            state.canvas_fields_folded.insert("Fold_MeshImport");
        }
        return true;
    }
    if !name.starts_with("MeshImp_") && !matches!(name, "Btn_MeshImpApply" | "Btn_MeshImpRevert" | "MeshImportReimportBtn") {
        return false;
    }
    let Some(path) = state.selected_asset.clone() else { return true; };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") { return true; }

    if name == "MeshImportReimportBtn" {
        invalidate_meta_for_path(&path);
        state.reimport_selected_asset();
        state.status_message = "Reimported mesh asset".into();
        return true;
    }
    if name == "Btn_MeshImpRevert" {
        clear_draft_for_path(&path);
        state.status_message = "Reverted mesh import settings".into();
        return true;
    }
    if name == "Btn_MeshImpApply" {
        let saved = cached_settings(&path, state.asset_index_revision);
        let draft = CACHE.with(|cache| cache.borrow().drafts.get(&path).copied()).unwrap_or(saved);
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

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn build_caches_meta_reads_clears_on_project_switch_and_reimport_invalidates() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/mesh-import-cache");
        std::fs::create_dir_all(&artifacts).unwrap();
        let stage_a = me_project::StagingDir::new(&artifacts).unwrap();
        let stage_b = me_project::StagingDir::new(&artifacts).unwrap();
        let glb = stage_a.path().join("Model.glb");
        std::fs::write(&glb, b"glTF").unwrap();
        AssetMeta::for_path("Model.glb", ImporterKind::GltfMesh).write(&glb).unwrap();

        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::for_project(stage_a.path().into(), stage_a.path().into());
        state.selected_asset = Some(glb.clone());
        CACHE.with(|c| { *c.borrow_mut() = MeshImportCache::default(); });
        META_DISK_READS.with(|c| c.set(0));

        // First build performs exactly one .meta disk read (not two).
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", me_ui::WidgetKind::Panel, me_ui::UiStyle::default());
        build(&mut tree, &state, root, &glb, 280.0);
        assert_eq!(META_DISK_READS.with(Cell::get), 1);
        assert!(tree.find_by_name("MeshImportReimportBtn").is_some());

        // Second build hits the cache with zero extra disk reads.
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", me_ui::WidgetKind::Panel, me_ui::UiStyle::default());
        build(&mut tree, &state, root, &glb, 280.0);
        assert_eq!(META_DISK_READS.with(Cell::get), 1);

        // Draft is stored and cleared on project switch.
        assert!(command("MeshImp_Base_2", &mut state, &mut app));
        assert_eq!(current_draft(&glb).compression, MeshCompression::Medium);
        let other = EditorState::for_project(stage_b.path().into(), stage_b.path().into());
        sync_project_context(&other);
        assert!(CACHE.with(|c| c.borrow().drafts.is_empty() && c.borrow().meta.is_empty()));

        // Reimport invalidates cached meta.
        sync_project_context(&state);
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", me_ui::WidgetKind::Panel, me_ui::UiStyle::default());
        build(&mut tree, &state, root, &glb, 280.0);
        let before = META_DISK_READS.with(Cell::get);
        assert!(command("MeshImportReimportBtn", &mut state, &mut app));
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", me_ui::WidgetKind::Panel, me_ui::UiStyle::default());
        build(&mut tree, &state, root, &glb, 280.0);
        assert_eq!(META_DISK_READS.with(Cell::get), before + 1);
    }
}
