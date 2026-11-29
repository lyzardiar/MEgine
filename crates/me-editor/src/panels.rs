//! Reference-matched Left Tree Panels (`Hierarchy` grouped collapsible tree + `Assets` nested tree).

use crate::state::{EditorState, FocusedInput};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
use me_scene::SceneName;
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const HDR_BG: [f32; 4] = [0.058, 0.064, 0.084, 1.0];
const INPUT_BG: [f32; 4] = [0.045, 0.050, 0.068, 1.0];

pub fn build_hierarchy_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "HierarchyPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            fill_color: theme.bg_panel,
            clip_children: true,
            ..Default::default()
        },
    );

    // 26px Panel Header (`Hierarchy` + `+` / `Dup` / `Del`)
    let hdr = tree.spawn(
        "HierarchyHeaderBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(26.0),
            padding: 3.0,
            gap: 3.0,
            border_width: 1.0,
            fill_color: HDR_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let title = tree.spawn(
        "HierarchyTitle",
        WidgetKind::Label { text: "  Hierarchy".into(), font_size: 12.0 },
        UiStyle { width: Some((w - 102.0).max(60.0)), height: Some(20.0), text_color: theme.text_primary, ..Default::default() },
    );
    let add_btn = hdr_icon_btn(tree, "Menu_GameObject", "+", 22.0, theme);
    let dup_btn = hdr_icon_btn(tree, "HierDupBtn", "D", 22.0, theme);
    let del_btn = hdr_icon_btn(tree, "HierDelBtn", "x", 22.0, theme);
    for c in [title, add_btn, dup_btn, del_btn] {
        tree.add_child(hdr, c);
    }
    tree.add_child(panel, hdr);

    let body = tree.spawn(
        "HierarchyBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some((h - 26.0).max(60.0)),
            padding: 5.0,
            gap: 2.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 10.0).max(120.0);

    // Recessed Search Box
    let focused = state.focused_input == FocusedInput::HierarchySearch;
    let search = tree.spawn(
        "HierarchySearchInput",
        WidgetKind::TextInput {
            value: state.hierarchy_search.clone(),
            placeholder: "Search...".into(),
            focused,
            ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
        },
        UiStyle {
            width: Some(iw),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: INPUT_BG,
            border_color: if focused { theme.accent } else { theme.border },
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(body, search);

    // Collect & group scene entities into Camera / Lighting / Geometry for clean nested tree!
    let filter = state.hierarchy_search.trim().to_ascii_lowercase();
    let mut cams: Vec<(Entity, String)> = Vec::new();
    let mut lights: Vec<(Entity, String, bool)> = Vec::new();
    let mut meshes: Vec<(Entity, String)> = Vec::new();
    let mut others: Vec<(Entity, String)> = Vec::new();

    let mut q = app.world.query_filtered::<(
        Entity,
        &SceneName,
        Option<&Camera3D>,
        Option<&DirectionalLight>,
        Option<&PointLight>,
        Option<&MeshRenderer>,
    ), me_ecs::With<LocalTransform>>();
    for (e, name, cam, sun, pt, mesh) in q.iter(&app.world) {
        if !filter.is_empty() && !name.0.to_ascii_lowercase().contains(&filter) {
            continue;
        }
        if cam.is_some() {
            cams.push((e, name.0.clone()));
        } else if sun.is_some() || pt.is_some() {
            lights.push((e, name.0.clone(), sun.is_some()));
        } else if mesh.is_some() {
            meshes.push((e, name.0.clone()));
        } else {
            others.push((e, name.0.clone()));
        }
    }
    cams.sort_by(|a, b| a.1.cmp(&b.1));
    lights.sort_by(|a, b| a.1.cmp(&b.1));
    meshes.sort_by(|a, b| a.1.cmp(&b.1));
    others.sort_by(|a, b| a.1.cmp(&b.1));

    // Scene Root Node (`v  Main.mscene.ron`)
    let scene_label = state.active_scene_name.trim_end_matches(".mscene.ron").trim_end_matches(".scene");
    let root_row = tree.spawn(
        "HierSceneRoot",
        WidgetKind::Label { text: format!("v  {scene_label}"), font_size: 12.0 },
        UiStyle { width: Some(iw), height: Some(21.0), text_color: theme.text_primary, ..Default::default() },
    );
    tree.add_child(body, root_row);

    let max_rows = (((h - 86.0) / 22.0).floor() as usize).clamp(4, 26);
    let mut emitted = 0usize;

    // Cameras right under Scene root (like reference `Main Camera`)
    for (e, name) in cams {
        if emitted >= max_rows { break; }
        add_entity_tree_row(tree, body, e, &name, 1, [0.24, 0.78, 0.74, 1.0], state, theme, w);
        emitted += 1;
    }

    // Collapsible `Lighting` folder group
    if !lights.is_empty() && emitted < max_rows {
        let caret = if state.fold_hier_lights { ">" } else { "v" };
        add_folder_row(tree, body, "Fold_HierLights", &format!("  {caret}  Lighting"), [0.95, 0.74, 0.24, 1.0], w, theme);
        emitted += 1;
        if !state.fold_hier_lights {
            for (e, name, is_sun) in lights {
                if emitted >= max_rows { break; }
                let col = if is_sun { [0.98, 0.80, 0.28, 1.0] } else { [0.96, 0.56, 0.24, 1.0] };
                add_entity_tree_row(tree, body, e, &name, 2, col, state, theme, w);
                emitted += 1;
            }
        }
    }

    // Collapsible `Geometry` folder group
    if !meshes.is_empty() && emitted < max_rows {
        let caret = if state.fold_hier_geom { ">" } else { "v" };
        add_folder_row(tree, body, "Fold_HierGeom", &format!("  {caret}  Geometry"), [0.32, 0.62, 0.96, 1.0], w, theme);
        emitted += 1;
        if !state.fold_hier_geom {
            for (e, name) in meshes {
                if emitted >= max_rows { break; }
                add_entity_tree_row(tree, body, e, &name, 2, [0.56, 0.64, 0.76, 1.0], state, theme, w);
                emitted += 1;
            }
        }
    }

    for (e, name) in others {
        if emitted >= max_rows { break; }
        add_entity_tree_row(tree, body, e, &name, 1, theme.text_muted, state, theme, w);
        emitted += 1;
    }

    tree.add_child(panel, body);
    panel
}

#[allow(clippy::too_many_arguments)]
fn add_entity_tree_row(
    tree: &mut UiTree,
    parent: UiNodeId,
    e: Entity,
    name: &str,
    depth: usize,
    dot_col: [f32; 4],
    state: &EditorState,
    _theme: &Theme,
    panel_w: f32,
) {
    let selected = state.selected == Some(e);
    let indent = "    ".repeat(depth);
    let row = tree.spawn(
        format!("EntityRow_{}", e.to_bits()),
        WidgetKind::Button {
            label: format!("{indent}  {name}"),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(panel_w - 10.0),
            height: Some(21.0),
            corner_radius: 2.0,
            fill_color: if selected { state.accent.soft_tint() } else { [0.0; 4] },
            text_color: if selected { [1.0, 1.0, 1.0, 1.0] } else { [0.84, 0.87, 0.92, 1.0] },
            clip_children: true,
            text_align_left: true,
            ..Default::default()
        },
    );
    // Crisp node type dot positioned cleanly at the tree indent level!
    let dot_x = 10.0 + (depth as f32) * 14.0;
    let dot = tree.spawn(
        format!("EntityRow_{}_Stripe", e.to_bits()),
        WidgetKind::Panel,
        UiStyle {
            width: Some(6.0),
            height: Some(6.0),
            corner_radius: 3.0,
            fill_color: if selected { [1.0, 1.0, 1.0, 0.95] } else { dot_col },
            absolute_pos: Some([dot_x, 7.5]),
            ..Default::default()
        },
    );
    tree.add_child(row, dot);
    tree.add_child(parent, row);
}

fn add_folder_row(
    tree: &mut UiTree,
    parent: UiNodeId,
    id: &str,
    label: &str,
    icon_col: [f32; 4],
    panel_w: f32,
    theme: &Theme,
) {
    let row = tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(panel_w - 10.0),
            height: Some(21.0),
            fill_color: [0.0; 4],
            text_color: theme.text_primary,
            text_align_left: true,
            clip_children: true,
            ..Default::default()
        },
    );
    let badge = tree.spawn(
        format!("{id}_Stripe"),
        WidgetKind::Panel,
        UiStyle {
            width: Some(3.0),
            height: Some(11.0),
            corner_radius: 1.5,
            fill_color: icon_col,
            absolute_pos: Some([4.0, 5.0]),
            ..Default::default()
        },
    );
    tree.add_child(row, badge);
    tree.add_child(parent, row);
}

/// Bottom-Left Nested Tree `Assets` Panel (matching the reference's left-column Assets tree!).
pub fn build_assets_tree_panel(
    tree: &mut UiTree,
    theme: &Theme,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "AssetsTreePanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            fill_color: theme.bg_panel,
            clip_children: true,
            ..Default::default()
        },
    );

    let hdr = tree.spawn(
        "AssetsHeaderBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(26.0),
            padding: 3.0,
            gap: 3.0,
            border_width: 1.0,
            fill_color: HDR_BG,
            border_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let title = tree.spawn(
        "AssetsTitle",
        WidgetKind::Label { text: "  Assets".into(), font_size: 12.0 },
        UiStyle { width: Some((w - 64.0).max(60.0)), height: Some(20.0), text_color: theme.text_primary, ..Default::default() },
    );
    let up_btn = hdr_icon_btn(tree, "AssetUpBtn", "..", 24.0, theme);
    let add_btn = hdr_icon_btn(tree, "Menu_Assets", "+", 22.0, theme);
    for c in [title, up_btn, add_btn] {
        tree.add_child(hdr, c);
    }
    tree.add_child(panel, hdr);

    let body = tree.spawn(
        "AssetsBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some((h - 26.0).max(60.0)),
            padding: 5.0,
            gap: 2.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 10.0).max(120.0);

    let focused = state.focused_input == FocusedInput::AssetSearch;
    let search = tree.spawn(
        "AssetSearchInput",
        WidgetKind::TextInput {
            value: state.asset_search.clone(),
            placeholder: "Search...".into(),
            focused,
            ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
        },
        UiStyle {
            width: Some(iw),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: INPUT_BG,
            border_color: if focused { theme.accent } else { theme.border },
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    tree.add_child(body, search);

    let rel_cur = state
        .current_dir
        .strip_prefix(&state.project_root)
        .unwrap_or(&state.current_dir)
        .to_string_lossy()
        .replace('\\', "/");

    let max_rows = (((h - 62.0) / 21.0).floor() as usize).clamp(4, 16);
    let mut emitted = 0usize;

    // Workspace Quick Tree Roots (deduplicated from live disk entries below)
    for (id, label, target) in [
        ("AssetDir_Root", "v  Workspace", ""),
        ("AssetDir_Samples", "   v  samples-v2", "samples-v2"),
        ("AssetDir_Crates", "   >  crates", "crates"),
        ("AssetDir_Plugins", "   >  plugins", "plugins"),
    ] {
        if emitted >= max_rows { break; }
        let active = rel_cur == target;
        let row = tree.spawn(
            id,
            WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(iw),
                height: Some(20.0),
                corner_radius: 2.0,
                fill_color: if active { state.accent.soft_tint() } else { [0.0; 4] },
                text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { [0.82, 0.85, 0.90, 1.0] },
                text_align_left: true,
                clip_children: true,
                ..Default::default()
            },
        );
        let dot = tree.spawn(
            format!("{id}_Stripe"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(5.0),
                height: Some(5.0),
                corner_radius: 1.5,
                fill_color: [0.94, 0.72, 0.24, 1.0],
                absolute_pos: Some([3.0, 7.5]),
                ..Default::default()
            },
        );
        tree.add_child(row, dot);
        tree.add_child(body, row);
        emitted += 1;
    }

    // Live Disk Entries inside active directory
    let filter = state.asset_search.trim().to_ascii_lowercase();
    for (idx, entry) in state.disk_entries.iter().enumerate() {
        if emitted >= max_rows { break; }
        if !filter.is_empty() && !entry.name.to_ascii_lowercase().contains(&filter) {
            continue;
        }
        let col = if entry.is_dir {
            [0.94, 0.72, 0.24, 1.0]
        } else if entry.name.ends_with(".mscene.ron") {
            theme.accent
        } else if entry.ext == "glb" || entry.ext == "gltf" {
            [0.26, 0.58, 0.96, 1.0]
        } else if matches!(entry.ext.as_str(), "rs" | "js" | "ts") {
            [0.20, 0.80, 0.50, 1.0]
        } else {
            theme.text_muted
        };
        let prefix = if entry.is_dir { "      > " } else { "        " };
        let row = tree.spawn(
            format!("AssetEntry_{idx}"),
            WidgetKind::Button {
                label: format!("{prefix}{}", entry.name),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(iw),
                height: Some(20.0),
                fill_color: [0.0; 4],
                text_color: [0.76, 0.80, 0.87, 1.0],
                text_align_left: true,
                clip_children: true,
                ..Default::default()
            },
        );
        let dot = tree.spawn(
            format!("AssetEntry_{idx}_Stripe"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(5.0),
                height: Some(5.0),
                corner_radius: 2.5,
                fill_color: col,
                absolute_pos: Some([18.0, 7.5]),
                ..Default::default()
            },
        );
        tree.add_child(row, dot);
        tree.add_child(body, row);
        emitted += 1;
    }

    tree.add_child(panel, body);
    panel
}

fn hdr_icon_btn(tree: &mut UiTree, id: &str, label: &str, w: f32, theme: &Theme) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle { width: Some(w), height: Some(19.0), corner_radius: 3.0, fill_color: [0.0; 4], text_color: theme.text_muted, ..Default::default() },
    )
}
