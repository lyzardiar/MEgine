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
use std::{fs::Metadata, path::Path};

pub(crate) mod code_preview;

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
    // Validate before any script metadata/schema access as well as before previewing source.
    let checked = if preview { code_preview::metadata(state, path) } else { std::fs::metadata(path).map_err(|_| "Unavailable") };
    let metadata = checked.as_ref().ok();
    let is_file = metadata.is_some_and(Metadata::is_file);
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
    let is_dir = metadata.is_some_and(Metadata::is_dir);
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
    if let Some(md) = metadata.filter(|md| md.is_file())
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
        code_preview::attach(tree, content, state, path, [w, h], checked.err());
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
}
