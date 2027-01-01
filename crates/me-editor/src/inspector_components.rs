//! Extended Unity Inspector sections:
//! - Real `RigidBody3D`, `Collider3D`, `AudioSource`, `AudioListener`, `TimelinePlayer` components (with `⋮` menu)
//! - Asset Inspector (delegates `.glb`/`.gltf` models to `mesh_inspector::build_glb_model_inspector`).

use crate::insp_widgets::{checkbox_row, component_header, prop_row, section_body, inspector_slider};
use crate::kit;
use crate::mesh_inspector::build_glb_model_inspector;
use crate::panels::asset_icon;
use crate::state::{CompKind, EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_anim::AnimatorController;
use me_app::App;
use me_ecs::Entity;
#[path = "inspector_animator.rs"]
pub(crate) mod animator;
#[path = "physics_3d.rs"]
pub(crate) mod physics_3d;
pub(crate) mod static_preview;
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{cell::RefCell, path::{Path, PathBuf}, time::{Duration, Instant}};

#[cfg(test)]
use std::cell::Cell;

pub(crate) mod code_preview;

const ASSET_STAT_TTL: Duration = Duration::from_millis(500);

#[derive(Clone)]
struct AssetFileStat {
    project_root: PathBuf,
    path: PathBuf,
    preview: bool,
    cached_at: Instant,
    asset_db_revision: u64,
    is_file: bool,
    is_dir: bool,
    byte_len: u64,
    image_dims: Option<(u32, u32)>,
    unavailable: bool,
    error: Option<&'static str>,
}

thread_local! {
    static ASSET_STAT_CACHE: RefCell<Option<AssetFileStat>> = const { RefCell::new(None) };
    #[cfg(test)]
    static IMAGE_DIM_READS: Cell<usize> = const { Cell::new(0) };
}

fn asset_file_stat(state: &EditorState, path: &Path, ext: &str, preview: bool) -> AssetFileStat {
    let revision = state.asset_index_revision;
    if let Some(hit) = ASSET_STAT_CACHE.with(|cache| {
        cache.borrow().as_ref().filter(|entry| {
            entry.asset_db_revision == revision
                && entry.project_root == state.project_root
                && entry.preview == preview
                && entry.path == path
                && entry.cached_at.elapsed() < ASSET_STAT_TTL
        }).cloned()
    }) {
        return hit;
    }

    // Validate before any script metadata/schema access as well as before previewing source.
    let checked = if preview { code_preview::metadata(state, path) } else { std::fs::metadata(path).map_err(|_| "Unavailable") };
    let (is_file, is_dir, byte_len, unavailable, error) = match &checked {
        Ok(md) => (md.is_file(), md.is_dir(), md.len(), false, None),
        Err(err) => (false, false, 0, true, Some(*err)),
    };
    let image_dims = if is_file && matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "tga") {
        #[cfg(test)]
        IMAGE_DIM_READS.with(|c| c.set(c.get() + 1));
        image::image_dimensions(path).ok()
    } else {
        None
    };
    let stat = AssetFileStat {
        project_root: state.project_root.clone(),
        path: path.to_path_buf(),
        preview,
        cached_at: Instant::now(),
        asset_db_revision: revision,
        is_file,
        is_dir,
        byte_len,
        image_dims,
        unavailable,
        error,
    };
    ASSET_STAT_CACHE.with(|cache| *cache.borrow_mut() = Some(stat.clone()));
    stat
}

fn animation_picker(tree: &mut UiTree, state: &EditorState, id: &str, value: &str, kind: CompKind) -> UiNodeId {
    let field = crate::insp_widgets::picker_field(tree, state, id, None, value, state.open_menu == OpenMenu::AnimationPick(kind));
    let node = tree.get_mut(field).unwrap();
    node.accessible_label = Some(format!("{}: {value}", kind.label()));
    node.style.pad = Some([4.0, 0.0, 3.0, 0.0]);
    node.style.gap = 2.0;
    crate::controls::material_drop::highlight(state, tree, field);
    field
}

pub fn build_extended_components(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, e: Entity) {
    let width = crate::insp_widgets::inspector_available_width(tree, content);
    crate::inspector_environment_3d::build(tree, app, state, content, e);
    crate::inspector_terrain_3d::build(tree, app, state, content, e);
    crate::inspector_wave12::build(tree, app, state, content, e);
    crate::inspector_wave13::build(tree, app, state, content, e);
    crate::extensions::v2_host::build_extension_inspectors(tree, app, state, content, e);
    crate::inspector_humanoid::build(tree, app, state, content, e);
    crate::inspector_timeline_director::build(tree, app, state, content, e);
    physics_3d::build_inspector(tree, app, state, content, e, width);

    if let Some(tl) = crate::legacy_animation::timeline(state, app, e) {
        let (playhead, playing) = crate::legacy_animation::preview_clock(state, e, tl);
        let open = !state.fold_timeline;
        component_header(
            tree,
            state,
            content,
            "Fold_Timeline",
            Some((ic::ACTIVITY, pk::IC_ANIM)),
            "Timeline Player",
            open,
            Some(("CompMenu_Timeline", ic::MORE_VERTICAL)),
        );
        if open {
            let sec = section_body(tree, "InspTlBody");
            tree.add_child(content, sec);
            crate::insp_widgets::inspector_slider_range(tree, state, sec, "Slider_TlTime", "Playhead (s)", playhead, (0.0, tl.duration.max(0.5)));
            inspector_slider(tree, state, sec, "Slider_TlDur", "Duration (s)", tl.duration);
            checkbox_row(tree, sec, "TlPlayToggle", if state.is_playing { "Playing" } else { "Preview" }, playing);
            checkbox_row(tree, sec, "TlLoopToggle", "Looping", tl.looping);
            let kr = crate::insp_widgets::property_rows(tree, sec, "TlKeysRow", "Keyframes", 164.0, 4.0).1;
            let counts = format!("{}p · {}r · {}s", tl.translation_keys.len(), tl.rotation_keys.len(), tl.scale_keys.len());
            let kl = animation_picker(tree, state, "TimelinePickBtn", &counts, CompKind::Timeline);
            let open_tl = kit::text_btn(tree, state, "TlOpenWindow", None, "Open", false, 22.0, true, false, pk::PINK);
            tree.add_child(kr, kl);
            tree.add_child(kr, open_tl);
        }
    }

    if let Some(ctrl) = app.world.get::<AnimatorController>(e) {
        let open = !state.fold_animator;
        component_header(
            tree,
            state,
            content,
            "Fold_Animator",
            Some((ic::GIT_BRANCH, pk::IC_ANIM)),
            "Animator Controller",
            open,
            Some(("CompMenu_Animator", ic::MORE_VERTICAL)),
        );
        if open { animator::build(tree, state, content, ctrl); }
    }
}

pub fn build_asset_inspector(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let has_viewer = crate::project_panel::thumbnails::supports_inspector(path);
    let preview = !has_viewer && code_preview::supports(&ext);
    let stat = asset_file_stat(state, path, &ext, preview);
    let is_file = stat.is_file;
    let script = is_file && crate::inspector_panel::script_assets::is_script(path);
    if matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") && is_file {
        return build_glb_model_inspector(tree, state, path, w, h);
    }

    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: crate::inspector_style::SURFACE, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let visual = is_file && has_viewer;
    let content = tree.spawn(
        "InspectorContent",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 0.0, width: Some(w), absolute_pos: (script || visual).then_some([0.0, -state.insp_scroll]), ..Default::default() },
    );
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let is_dir = stat.is_dir;
    let fake_entry = crate::state::DiskAssetEntry { name: name.clone(), path: path.to_path_buf(), is_dir, ext: ext.clone() };
    let (glyph, color) = asset_icon(&fake_entry, false);

    const HEADER_H: f32 = 44.0;
    const ACTIONS_H: f32 = 38.0;
    let hdr = kit::row(tree, "AssetInspHdr", HEADER_H, 10.0, [14.0, 14.0]);
    let icn = kit::icon(tree, "AssetInspHdr::ic", glyph, 20.0, color);
    let title = kit::text_grow(tree, "AssetInspHdr::lbl", &name, 13.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, icn);
    tree.add_child(hdr, title);
    tree.add_child(content, hdr);
    let sep = kit::hline(tree, "AssetInsp::sep1");
    tree.add_child(content, sep);

    let sec = section_body(tree, "AssetInspMeta");
    meta_row(tree, sec, "Path", &state.asset_rel(path));
    if script {
        let guid = crate::inspector_panel::script_assets::safe_meta(state, path).map_or_else(|| "Unassigned".into(), |meta| meta.guid.to_string());
        meta_row(tree, sec, "GUID", &guid);
    }
    meta_row(
        tree,
        sec,
        "Type",
        if is_dir {
            "Folder"
        } else if ext == "mscene" || name.ends_with(".mscene.ron") {
            "MEngine Scene"
        } else if name.ends_with(".mat.ron") {
            "Material"
        } else if name.ends_with(".prefab.ron") {
            "Prefab"
        } else {
            &ext
        },
    );
    if !stat.unavailable && stat.is_file {
        let len = stat.byte_len;
        let sz = if len >= 1024 * 1024 {
            format!("{:.2} MB", len as f64 / (1024.0 * 1024.0))
        } else if len >= 1024 {
            format!("{:.1} KB", len as f64 / 1024.0)
        } else {
            format!("{len} B")
        };
        meta_row(tree, sec, "Size", &sz);
    }
    if let Some((iw, ih)) = stat.image_dims {
        meta_row(tree, sec, "Resolution", &format!("{iw} x {ih} px"));
    }
    tree.add_child(content, sec);

    if script { crate::inspector_panel::script::asset_summary(tree, state, content, path, w); }
    let scene = !is_dir && (ext == "mscene" || crate::scene_document::is_scene_document(path));
    let padding = if w < 260.0 { 8.0 } else { 14.0 };
    let available = w - 2.0 * padding;
    let open_width = if scene { kit::text_btn_width("Open Scene", true, false) + 8.0 } else { 0.0 };
    let compact = open_width + kit::text_btn_width("Show in Explorer", true, false) > available;
    let act = kit::row(tree, "AssetInspActions", ACTIONS_H, 8.0, [padding; 2]);
    if scene {
        let b = kit::text_btn(tree, state, "AssetOpenSelectedBtn", (!compact).then_some(ic::IMPORT), if compact { "Open" } else { "Open Scene" }, false, 26.0, true, false, pk::PINK);
        tree.get_mut(b).unwrap().accessible_label = Some("Open Scene".into());
        tree.add_child(act, b);
    }
    let rev = kit::text_btn(tree, state, "AssetRevealBtn", (!compact).then_some(ic::FOLDER_OPEN), if compact { "Reveal" } else { "Show in Explorer" }, false, 26.0, true, false, pk::TEXT);
    tree.get_mut(rev).unwrap().accessible_label = Some("Show in Explorer".into());
    tree.add_child(act, rev);
    tree.add_child(content, act);
    if visual {
        let metadata = tree.get(sec).unwrap();
        let [_, top, _, bottom] = metadata.style.padding_sides();
        let rows = metadata.children.len();
        let meta_h = top + bottom + rows as f32 * crate::insp_widgets::FIELD_H
            + rows.saturating_sub(1) as f32 * metadata.style.gap;
        // Keep the grip reachable in a short Inspector. Very small windows can still scroll.
        let room = (h - HEADER_H - 1.0 - meta_h - ACTIONS_H).max(138.0);
        static_preview::attach(tree, content, state, path, w, room);
    }

    if preview && !is_dir {
        code_preview::attach(tree, content, state, path, [w, h], stat.error);
    }

    tree.add_child(body, content);
    body
}

fn meta_row(tree: &mut UiTree, parent: UiNodeId, label: &str, val: &str) {
    let r = prop_row(tree, parent, &format!("AssetMeta_{label}"), label);
    let t = kit::text_grow(tree, format!("AssetMeta_{label}::v"), val, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(r, t);
}

#[cfg(test)]
mod asset_preview_tests {
    use super::*;

    pub(super) fn stage() -> me_project::StagingDir {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
        std::fs::create_dir_all(&artifacts).unwrap();
        me_project::StagingDir::new(&artifacts).unwrap()
    }

    #[test]
    fn static_asset_preview_slots_follow_selection_and_skip_unsupported_types() {
        let stage = stage();
        let state = EditorState::default();
        for (name, visual) in [("Paint.mat.ron", true), ("Map.mscene.ron", true), ("Hud.prefab.ron", true),
            ("Frame.mscene.bin", true), ("Hud.prefab.bin", false), ("Notes.txt", false)]
        {
            let path = stage.path().join(name);
            std::fs::write(&path, []).unwrap();
            let mut tree = UiTree::new();
            let root = build_asset_inspector(&mut tree, &state, &path, 200.0, 400.0);
            tree.set_root(root);
            tree.compute_layout(200.0, 400.0);
            let mut titles = tree.iter().filter_map(|(_, node)| match &node.kind {
                WidgetKind::ViewportSlot { view_id, title } if *view_id == crate::project_panel::thumbnails::INSPECTOR_PREVIEW => Some(title.as_str()),
                _ => None,
            });
            assert_eq!(titles.next(), visual.then(|| path.to_str().unwrap()));
            assert!(titles.next().is_none());
        }
    }

    #[test]
    fn asset_file_stat_caches_image_dimensions_and_refreshes_on_path_or_revision() {
        let stage = stage();
        let png_a = stage.path().join("a.png");
        let png_b = stage.path().join("b.png");
        let img_a = image::RgbaImage::new(8, 4);
        let img_b = image::RgbaImage::new(16, 12);
        img_a.save(&png_a).unwrap();
        img_b.save(&png_b).unwrap();

        let mut state = EditorState::default();
        ASSET_STAT_CACHE.with(|c| *c.borrow_mut() = None);
        IMAGE_DIM_READS.with(|c| c.set(0));

        let mut tree = UiTree::new();
        let root = build_asset_inspector(&mut tree, &state, &png_a, 240.0, 400.0);
        tree.set_root(root);
        assert_eq!(IMAGE_DIM_READS.with(Cell::get), 1);

        // Second build on same asset within TTL performs zero image header reads.
        let mut tree = UiTree::new();
        let root = build_asset_inspector(&mut tree, &state, &png_a, 240.0, 400.0);
        tree.set_root(root);
        assert_eq!(IMAGE_DIM_READS.with(Cell::get), 1);
        assert!(tree.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text == "8 x 4 px")));

        // Revision bump forces refresh.
        state.asset_index_revision += 1;
        let mut tree = UiTree::new();
        build_asset_inspector(&mut tree, &state, &png_a, 240.0, 400.0);
        assert_eq!(IMAGE_DIM_READS.with(Cell::get), 2);

        // Switching path refreshes immediately and updates dimensions.
        let mut tree = UiTree::new();
        let root = build_asset_inspector(&mut tree, &state, &png_b, 240.0, 400.0);
        tree.set_root(root);
        assert_eq!(IMAGE_DIM_READS.with(Cell::get), 3);
        assert!(tree.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text == "16 x 12 px")));
    }

    #[test]
    fn asset_file_stat_does_not_reuse_unvalidated_non_preview_entry_for_preview() {
        let stage = stage();
        let outside = stage.path().join("note.txt");
        std::fs::write(&outside, "secret").unwrap();
        let project = stage.path().join("proj");
        let assets = project.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let state = EditorState::for_project(project, assets);
        ASSET_STAT_CACHE.with(|c| *c.borrow_mut() = None);

        // Non-preview call succeeds and populates cache for `outside`.
        let non_preview = asset_file_stat(&state, &outside, "txt", false);
        assert!(!non_preview.unavailable);

        // Preview call on the exact same path must NOT reuse the non-preview entry.
        let preview = asset_file_stat(&state, &outside, "txt", true);
        assert!(preview.unavailable);
        assert_eq!(preview.error, Some("Unsafe asset path"));
    }
}
