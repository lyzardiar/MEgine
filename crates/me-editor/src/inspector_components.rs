//! Extended Unity Inspector sections:
//! - Real `RigidBody3D`, `Collider3D`, `AudioSource`, `AudioListener`, `TimelinePlayer` components (with `⋮` menu)
//! - Asset Inspector (delegates `.glb`/`.gltf` models to `mesh_inspector::build_glb_model_inspector`).

use crate::insp_widgets::{checkbox_row, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::mesh_inspector::build_glb_model_inspector;
use crate::panels::asset_icon;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_anim::AnimatorController;
use me_app::App;
use me_ecs::Entity;
#[path = "physics_3d.rs"]
pub(crate) mod physics_3d;
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{cell::RefCell, fs::{File, Metadata}, io::Read, path::{Path, PathBuf}, time::SystemTime};

const CODE_PREVIEW_BYTES: u64 = 16 * 1024;

#[derive(Default)]
struct CodePreview {
    key: Option<(PathBuf, u64, Option<SystemTime>)>,
    lines: Vec<String>,
}

thread_local! {
    static CODE_PREVIEW: RefCell<CodePreview> = RefCell::new(CodePreview::default());
}

fn code_preview(path: &Path, metadata: &Metadata, mut show: impl FnMut(&[String])) {
    let stamp = (metadata.len(), metadata.modified().ok());
    CODE_PREVIEW.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.key.as_ref().is_some_and(|(cached, size, time)| cached == path && (*size, *time) == stamp) {
            cache.key = Some((path.to_owned(), stamp.0, stamp.1));
            cache.lines.clear();
            let mut bytes = Vec::new();
            if File::open(path).and_then(|file| file.take(CODE_PREVIEW_BYTES).read_to_end(&mut bytes)).is_ok()
                && !bytes.contains(&0)
            {
                cache.lines.extend(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}')
                    .lines().take(14).map(|line| line.chars().take(256).collect()));
            }
        }
        show(&cache.lines);
    });
}

pub fn build_extended_components(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, e: Entity) {
    let width = crate::insp_widgets::inspector_available_width(tree, content);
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
            slider_row(tree, sec, "Slider_TlTime", "Playhead (s)", playhead, 0.0, tl.duration.max(0.5));
            slider_row(tree, sec, "Slider_TlDur", "Duration (s)", tl.duration, 0.5, 30.0);
            checkbox_row(tree, sec, "TlPlayToggle", if state.is_playing { "Playing" } else { "Preview" }, playing);
            checkbox_row(tree, sec, "TlLoopToggle", "Looping", tl.looping);
            let kr = prop_row(tree, sec, "TlKeysRow", "Keyframes");
            let kl = kit::text_grow(
                tree,
                "TlKeys::lbl",
                &format!("{}p · {}r · {}s", tl.translation_keys.len(), tl.rotation_keys.len(), tl.scale_keys.len()),
                11.5,
                pk::MUTED,
                FontKind::Mono,
            );
            let open_tl = kit::text_btn(tree, state, "Win_Timeline", None, "Open", false, 22.0, true, false, pk::PINK);
            tree.add_child(kr, kl);
            tree.add_child(kr, open_tl);
            tree.add_child(content, sec);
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
        if open {
            let sec = section_body(tree, "InspAnimBody");
            let cr = prop_row(tree, sec, "AnimCtrlRow", "Controller");
            let cl = kit::text_grow(tree, "AnimCtrlRow::v", &format!("{}.controller", ctrl.controller_name), 11.5, pk::HI, FontKind::Sans);
            let open_an = kit::text_btn(tree, state, "Win_Animator", None, "Open Graph", false, 22.0, true, false, pk::PINK);
            tree.add_child(cr, cl);
            tree.add_child(cr, open_an);
            let sr = prop_row(tree, sec, "AnimStateRow", "Active State");
            let sl = kit::text_grow(
                tree,
                "AnimStateRow::v",
                &format!("{} ({:.0}%) · {} params", ctrl.current_state, ctrl.normalized_time * 100.0, ctrl.parameters.len()),
                11.0,
                pk::OK,
                FontKind::Mono,
            );
            tree.add_child(sr, sl);
            tree.add_child(content, sec);
        }
    }
}

pub fn build_asset_inspector(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let metadata = std::fs::metadata(path).ok();
    let is_file = metadata.as_ref().is_some_and(Metadata::is_file);
    let script = is_file && crate::inspector_panel::script_assets::is_script(path);
    if matches!(ext.as_str(), "glb" | "gltf") && is_file {
        return build_glb_model_inspector(tree, state, path, w, h);
    }

    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::SIDE, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let content = tree.spawn(
        "InspectorContent",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 0.0, width: Some(w), absolute_pos: script.then_some([0.0, -state.insp_scroll]), ..Default::default() },
    );
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let is_dir = metadata.as_ref().is_some_and(Metadata::is_dir);
    let fake_entry = crate::state::DiskAssetEntry { name: name.clone(), path: path.to_path_buf(), is_dir, ext: ext.clone() };
    let (glyph, color) = asset_icon(&fake_entry, false);

    let hdr = kit::row(tree, "AssetInspHdr", 44.0, 10.0, [14.0, 14.0]);
    let icn = kit::icon(tree, "AssetInspHdr::ic", glyph, 20.0, color);
    let title = kit::text_grow(tree, "AssetInspHdr::lbl", &name, 13.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, icn);
    tree.add_child(hdr, title);
    tree.add_child(content, hdr);
    let sep = kit::hline(tree, "AssetInsp::sep1");
    tree.add_child(content, sep);

    let visual = is_file && crate::project_panel::thumbnails::supports_inspector(path);
    if visual { attach_static_asset_preview(tree, content, path, w, h); }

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
    if let Some(md) = metadata.as_ref().filter(|md| md.is_file())
    {
        let sz = if md.len() >= 1024 * 1024 {
            format!("{:.2} MB", md.len() as f64 / (1024.0 * 1024.0))
        } else if md.len() >= 1024 {
            format!("{:.1} KB", md.len() as f64 / 1024.0)
        } else {
            format!("{} B", md.len())
        };
        meta_row(tree, sec, "Size", &sz);
    }
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "tga")
        && let Ok((iw, ih)) = image::image_dimensions(path)
    {
        meta_row(tree, sec, "Resolution", &format!("{iw} x {ih} px"));
    }
    tree.add_child(content, sec);

    if script { crate::inspector_panel::script::asset_summary(tree, state, content, path, w); }
    let act = kit::row(tree, "AssetInspActions", 38.0, 8.0, [14.0, 14.0]);
    if !is_dir && (ext == "mscene" || name.ends_with(".mscene.ron")) {
        let b = kit::text_btn(tree, state, "AssetOpenSelectedBtn", Some(ic::IMPORT), "Open Scene", false, 26.0, true, false, pk::PINK);
        tree.add_child(act, b);
    }
    let rev = kit::text_btn(tree, state, "AssetRevealBtn", Some(ic::FOLDER_OPEN), "Show in Explorer", false, 26.0, true, false, pk::TEXT);
    tree.add_child(act, rev);
    tree.add_child(content, act);

    if !visual && matches!(ext.as_str(), "ron" | "js" | "mjs" | "ts" | "rs" | "wgsl" | "json" | "toml" | "md")
        && (!script || crate::inspector_panel::script_assets::safe_asset(state, &state.rel_path(path)).is_some())
        && let Some(metadata) = metadata.as_ref().filter(|md| md.is_file())
    {
        code_preview(path, metadata, |lines| {
            if lines.is_empty() { return; }
            let sep2 = kit::hline(tree, "AssetInsp::sep2");
            tree.add_child(content, sep2);
            let box_p = tree.spawn(
                "AssetCodePreview",
                WidgetKind::Panel,
                UiStyle { direction: FlexDir::Column, gap: 2.0, pad: Some([14.0, 8.0, 14.0, 10.0]), flex_shrink: 0.0, ..Default::default() },
            );
            let ph = kit::text(tree, "AssetCodePreview::h", "Preview", 11.5, pk::MUTED, FontKind::SansSemibold, None);
            tree.add_child(box_p, ph);
            for (idx, line) in lines.iter().enumerate() {
                let l = tree.spawn(
                    format!("AssetCode::l{idx}"),
                    WidgetKind::Label { text: line.to_owned(), font_size: 11.0 },
                    UiStyle { height: Some(15.0), text_color: pk::TEXT, text_align: TextAlign::Left, font: FontKind::Mono, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
                );
                tree.add_child(box_p, l);
            }
            tree.add_child(content, box_p);
        });
    }

    tree.add_child(body, content);
    body
}

pub(crate) fn attach_static_asset_preview(tree: &mut UiTree, parent: UiNodeId, path: &Path, w: f32, h: f32) {
    if w > 28.0 && h > 88.0 {
        let size = (w - 28.0).min((h * 0.42).max(64.0)).min(192.0);
        let caption = kit::text(tree, "AssetInspectorPreviewCaption", "Static asset preview", 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(parent, caption);
        let row = tree.spawn("AssetInspectorPreviewRow", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, height: Some(size), justify: Some(me_ui::Align::Center),
            flex_shrink: 0.0, ..Default::default()
        });
        let area = tree.spawn("AssetInspectorPreview", WidgetKind::Panel, UiStyle {
            width: Some(size), height: Some(size), flex_shrink: 0.0,
            clip_children: true, fill_color: pk::EDITOR, ..Default::default()
        });
        let placeholder = kit::text(tree, "AssetInspectorPreview::placeholder", "Loading or unavailable",
            10.5, pk::MUTED, FontKind::Sans, Some(size));
        let style = tree.get(placeholder).unwrap().style;
        tree.set_style(placeholder, UiStyle { height: Some(size), text_align: TextAlign::Center,
            hit_test_transparent: true, ..style });
        tree.add_child(area, placeholder);
        crate::project_panel::thumbnails::attach_inspector(tree, area, path, size);
        tree.add_child(row, area);
        tree.add_child(parent, row);
    }
}

fn meta_row(tree: &mut UiTree, parent: UiNodeId, label: &str, val: &str) {
    let r = prop_row(tree, parent, &format!("AssetMeta_{label}"), label);
    let t = kit::text_grow(tree, format!("AssetMeta_{label}::v"), val, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(r, t);
}

#[cfg(test)]
mod asset_preview_tests {
    use super::*;

    fn stage() -> me_project::StagingDir {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
        std::fs::create_dir_all(&artifacts).unwrap();
        me_project::StagingDir::new(&artifacts).unwrap()
    }

    #[test]
    fn static_asset_preview_slots_follow_selection_and_skip_unsupported_types() {
        let stage = stage();
        let state = EditorState::default();
        for (name, visual) in [("Paint.mat.ron", true), ("Map.mscene.ron", true), ("Hud.prefab.ron", true),
            ("Frame.mscene.bin", false), ("Notes.txt", false)]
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
    fn asset_code_preview_caps_lines_and_reloads_on_stamp_change() {
        let stage = stage();
        let path = stage.path().join("large.ron");
        let mut source = "abcdefghijkl".repeat(2048);
        source.push_str("\nOUTSIDE THE PREFIX");
        std::fs::write(&path, source).unwrap();
        let initial_metadata = std::fs::metadata(&path).unwrap();
        code_preview(&path, &initial_metadata, |lines| {
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].chars().count(), 256);
            assert!(!lines[0].contains("OUTSIDE"));
        });
        std::fs::write(&path, "replacement").unwrap();
        code_preview(&path, &initial_metadata, |lines| assert_eq!(lines[0].chars().count(), 256));
        code_preview(&path, &std::fs::metadata(&path).unwrap(), |lines| {
            assert_eq!(lines, ["replacement"]);
        });
    }
}
