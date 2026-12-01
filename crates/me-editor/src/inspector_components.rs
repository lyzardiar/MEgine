//! Extended Unity Inspector sections:
//! - Real `RigidBody3D`, `Collider3D`, `AudioSource`, `AudioListener`, `TimelinePlayer` components (with `⋮` menu)
//! - Asset Inspector (delegates `.glb`/`.gltf` models to `mesh_inspector::build_glb_model_inspector`).

use crate::insp_widgets::{checkbox_row, component_header, picker_field, prop_row, section_body, slider_row};
use crate::kit;
use crate::mesh_inspector::build_glb_model_inspector;
use crate::panels::asset_icon;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_audio::{AudioListener, AudioSource};
use me_ecs::Entity;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

pub fn build_extended_components(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, e: Entity) {
    if let Some(rb) = app.world.get::<RigidBody3D>(e) {
        let open = !state.fold_rigidbody;
        component_header(
            tree,
            state,
            content,
            "Fold_RigidBody",
            Some((ic::PACKAGE, pk::IC_PHYSICS)),
            "Rigidbody 3D",
            open,
            Some(("CompMenu_RigidBody", ic::MORE_VERTICAL)),
        );
        if open {
            let sec = section_body(tree, "InspRbBody");
            let kind_lbl = match rb.kind {
                BodyKind::Dynamic => "Dynamic",
                BodyKind::Fixed => "Static (Fixed)",
                BodyKind::KinematicPosition => "Kinematic",
            };
            let r = prop_row(tree, sec, "RbKindRow", "Body Type");
            let f = picker_field(tree, state, "RbKindPickBtn", None, kind_lbl, state.open_menu == OpenMenu::BodyKindPick);
            tree.add_child(r, f);
            slider_row(tree, sec, "Slider_RbLinDamp", "Linear Damp", rb.linear_damping, 0.0, 10.0);
            slider_row(tree, sec, "Slider_RbAngDamp", "Angular Damp", rb.angular_damping, 0.0, 10.0);
            slider_row(tree, sec, "Slider_RbGravity", "Gravity Scale", rb.gravity_scale, -2.0, 4.0);
            tree.add_child(content, sec);
        }
    }

    if let Some(col) = app.world.get::<Collider3D>(e) {
        let open = !state.fold_collider;
        let shape_name = match col.shape {
            ColliderShape3D::Cuboid { .. } => "Box Collider",
            ColliderShape3D::Ball { .. } => "Sphere Collider",
            ColliderShape3D::CapsuleX { .. } | ColliderShape3D::CapsuleY { .. } | ColliderShape3D::CapsuleZ { .. } => "Capsule Collider",
        };
        component_header(
            tree,
            state,
            content,
            "Fold_Collider",
            Some((ic::BOX, pk::IC_PHYSICS)),
            shape_name,
            open,
            Some(("CompMenu_Collider", ic::MORE_VERTICAL)),
        );
        if open {
            let sec = section_body(tree, "InspColBody");
            let r = prop_row(tree, sec, "ColShapeRow", "Shape");
            let f = picker_field(tree, state, "ColShapePickBtn", None, shape_name, state.open_menu == OpenMenu::ColliderShapePick);
            tree.add_child(r, f);
            let sz = match col.shape {
                ColliderShape3D::Cuboid { half_extents } => half_extents.x,
                ColliderShape3D::Ball { radius } => radius,
                ColliderShape3D::CapsuleX { radius, .. } | ColliderShape3D::CapsuleY { radius, .. } | ColliderShape3D::CapsuleZ { radius, .. } => radius,
            };
            slider_row(tree, sec, "Slider_ColSize", "Size / Radius", sz, 0.05, 5.0);
            slider_row(tree, sec, "Slider_ColFriction", "Friction", col.friction, 0.0, 2.0);
            slider_row(tree, sec, "Slider_ColBounce", "Bounciness", col.restitution, 0.0, 1.0);
            checkbox_row(tree, sec, "ColTriggerToggle", "Is Trigger", col.is_sensor);
            tree.add_child(content, sec);
        }
    }

    if let Some(src) = app.world.get::<AudioSource>(e) {
        let open = !state.fold_audio;
        component_header(
            tree,
            state,
            content,
            "Fold_Audio",
            Some((ic::MUSIC, pk::IC_AUDIO)),
            "Audio Source",
            open,
            Some(("CompMenu_AudioSrc", ic::MORE_VERTICAL)),
        );
        if open {
            let sec = section_body(tree, "InspAudioBody");
            let clip_lbl = if src.clip_id.is_empty() { "(None)" } else { src.clip_id.as_str() };
            let r = prop_row(tree, sec, "AudioClipRow", "Audio Clip");
            let f = picker_field(tree, state, "AudioClipPickBtn", Some((ic::MUSIC, pk::IC_AUDIO)), clip_lbl, state.open_menu == OpenMenu::AudioClipPick);
            tree.add_child(r, f);
            slider_row(tree, sec, "Slider_AudioVol", "Volume", src.volume, 0.0, 1.0);
            slider_row(tree, sec, "Slider_AudioPitch", "Pitch", src.pitch as f32, 0.25, 3.0);
            checkbox_row(tree, sec, "AudioSpatialToggle", "3D Spatial", src.spatial);
            let play_r = prop_row(tree, sec, "AudioTestRow", "Preview");
            let pb = kit::text_btn(tree, state, "AudioPlayTestBtn", Some(ic::PLAY), "Play Clip", false, 24.0, true, false, pk::HI);
            tree.add_child(play_r, pb);
            tree.add_child(content, sec);
        }
    }

    if app.world.get::<AudioListener>(e).is_some() {
        component_header(
            tree,
            state,
            content,
            "Fold_AudioLst",
            Some((ic::BELL, pk::IC_AUDIO)),
            "Audio Listener",
            false,
            Some(("CompMenu_AudioLst", ic::MORE_VERTICAL)),
        );
    }

    if let Some(tl) = app.world.get::<TimelinePlayer>(e) {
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
            slider_row(tree, sec, "Slider_TlTime", "Playhead (s)", tl.time, 0.0, tl.duration.max(0.5));
            slider_row(tree, sec, "Slider_TlDur", "Duration (s)", tl.duration, 0.5, 30.0);
            checkbox_row(tree, sec, "TlPlayToggle", "Playing", tl.playing);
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
    let script = path.is_file() && crate::inspector_panel::script_assets::is_script(path);
    if matches!(ext.as_str(), "glb" | "gltf") && path.is_file() {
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
    let is_dir = path.is_dir();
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
    if let Ok(md) = std::fs::metadata(path)
        && !is_dir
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

    if matches!(ext.as_str(), "ron" | "js" | "mjs" | "ts" | "rs" | "wgsl" | "json" | "toml" | "md")
        && (!script || crate::inspector_panel::script_assets::safe_asset(state, &state.rel_path(path)).is_some())
        && let Ok(raw) = std::fs::read_to_string(path)
    {
        let sep2 = kit::hline(tree, "AssetInsp::sep2");
        tree.add_child(content, sep2);
        let box_p = tree.spawn(
            "AssetCodePreview",
            WidgetKind::Panel,
            UiStyle { direction: FlexDir::Column, gap: 2.0, pad: Some([14.0, 8.0, 14.0, 10.0]), flex_shrink: 0.0, ..Default::default() },
        );
        let ph = kit::text(tree, "AssetCodePreview::h", "Preview", 11.5, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(box_p, ph);
        for (idx, line) in raw.lines().take(14).enumerate() {
            let l = tree.spawn(
                format!("AssetCode::l{idx}"),
                WidgetKind::Label { text: line.to_owned(), font_size: 11.0 },
                UiStyle { height: Some(15.0), text_color: pk::TEXT, text_align: TextAlign::Left, font: FontKind::Mono, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(box_p, l);
        }
        tree.add_child(content, box_p);
    }

    tree.add_child(body, content);
    body
}

fn meta_row(tree: &mut UiTree, parent: UiNodeId, label: &str, val: &str) {
    let r = prop_row(tree, parent, &format!("AssetMeta_{label}"), label);
    let t = kit::text_grow(tree, format!("AssetMeta_{label}::v"), val, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(r, t);
}
