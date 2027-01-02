//! Inspector search/filter toolbar, post-build section filter engine,
//! component tooltip help registry, and Unity Static Flags menu builder.

use crate::inspector_style as style;
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub const TOOLBAR_H: f32 = 26.0;

/// Render the compact 26px Inspector search/filter & utility bar.
#[allow(clippy::too_many_arguments)]
pub fn build_filter_bar(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    tab_id: &str,
    query: &str,
    focused: bool,
    match_summary: Option<(usize, usize)>,
    w: f32,
) {
    let narrow = w < 240.0;
    let is_primary = tab_id == "inspector" || tab_id.is_empty();
    let tid = |base: &str| {
        if is_primary { base.to_owned() } else { format!("{base}_{tab_id}") }
    };
    let search_box_id = tid("InspSearchBox");
    let search_clear_id = tid("InspSearchClear");
    let collapse_id = tid("InspToolbarCollapseAll");
    let expand_id = tid("InspToolbarExpandAll");
    let dbg_id = tid("InspToolbarDebug");

    let bar = tree.spawn(
        tid("InspToolbar"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            height: Some(TOOLBAR_H),
            gap: if narrow { 2.0 } else { 4.0 },
            pad: Some([if narrow { 4.0 } else { 6.0 }, 0.0, if narrow { 4.0 } else { 6.0 }, 0.0]),
            align_items: Some(Align::Center),
            fill_color: style::GROUP,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let debug_mode = state.inspector_pro.debug_mode_for(tab_id);
    let box_id = tree.spawn(
        &search_box_id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(20.0),
            gap: 3.0,
            pad: Some([5.0, 0.0, 4.0, 0.0]),
            align_items: Some(Align::Center),
            corner_radius: 3.0,
            border_width: 1.0,
            border_color: if focused { pk::ACCENT } else { style::OUTLINE },
            fill_color: style::INPUT,
            clip_children: true,
            ..Default::default()
        },
    );
    let search_ic = kit::icon(tree, format!("{search_box_id}::ic"), ic::SEARCH, 11.5, if focused { pk::HI } else { pk::MUTED });
    tree.add_child(box_id, search_ic);

    if focused {
        let reserved = 5.0 + 11.5 + 3.0 + 4.0
            + if !narrow && match_summary.is_some() { 36.0 } else { 0.0 }
            + if !query.is_empty() { 19.0 } else { 0.0 };
        let buttons_w = if narrow { 4.0 * 2.0 + 2.0 * 3.0 + 20.0 + 20.0 + 34.0 } else { 6.0 * 2.0 + 4.0 * 3.0 + 20.0 + 20.0 + 46.0 };
        let inner_w = (w - buttons_w - reserved).max(24.0);
        let line = crate::name_edit::editable_line(tree, state, &search_box_id, "Filter...", inner_w);
        tree.add_child(box_id, line);
    } else {
        let display_text = if query.is_empty() { "Filter..." } else { query };
        let text_color = if query.is_empty() { pk::DIM } else { pk::HI };
        let q_lbl = kit::text_grow(tree, format!("{search_box_id}::text"), display_text, 11.0, text_color, FontKind::Sans);
        tree.add_child(box_id, q_lbl);
    }

    if !narrow
        && let Some((matched, total)) = match_summary
    {
        let badge = kit::text(
            tree,
            format!("{search_box_id}::badge"),
            &format!("{matched}/{total}"),
            10.0,
            if matched == 0 && total > 0 { pk::WARN } else { pk::MUTED },
            FontKind::Mono,
            None,
        );
        tree.add_child(box_id, badge);
    }

    if !query.is_empty() {
        let clear = kit::icon_btn(tree, state, &search_clear_id, ic::X, 16.0, 10.0, false, pk::MUTED);
        tree.add_child(box_id, clear);
    }
    tree.add_child(bar, box_id);

    let collapse = kit::icon_btn(tree, state, &collapse_id, ic::CHEVRON_UP, 20.0, 12.0, false, pk::MUTED);
    tree.get_mut(collapse).unwrap().accessible_label = Some("Collapse All".into());
    tree.add_child(bar, collapse);

    let expand = kit::icon_btn(tree, state, &expand_id, ic::CHEVRON_DOWN, 20.0, 12.0, false, pk::MUTED);
    tree.get_mut(expand).unwrap().accessible_label = Some("Expand All".into());
    tree.add_child(bar, expand);

    let dbg_hov = state.hovered == dbg_id;
    let dbg_border = if debug_mode || dbg_hov { pk::ACCENT } else { style::OUTLINE };
    let dbg_fill = if debug_mode {
        crate::theme_ext::with_alpha(pk::ACCENT_FILL, 0.38)
    } else if dbg_hov {
        pk::HOVER
    } else {
        style::INPUT
    };
    let dbg_text_col = if debug_mode { pk::HI } else { pk::TEXT };
    let dbg_btn = tree.spawn(
        &dbg_id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            height: Some(20.0),
            pad: Some([5.0, 0.0, 5.0, 0.0]),
            corner_radius: 10.0,
            border_width: 1.0,
            border_color: dbg_border,
            fill_color: dbg_fill,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let dbg_lbl = kit::text(tree, format!("{dbg_id}::lbl"), if narrow { "Dbg" } else { "Debug" }, 10.0, dbg_text_col, FontKind::SansSemibold, None);
    tree.add_child(dbg_btn, dbg_lbl);
    tree.add_child(bar, dbg_btn);

    tree.add_child(parent, bar);
}

/// Post-build section filter over top-level component sections in `content` starting at `start_idx`.
///
/// Groups contiguous `[optional ::top separator, header, optional body]` spans (or standalone panels).
/// Matches `query` (case-insensitive multi-word AND match) against component title text, node names,
/// and all descendant `Label` texts inside the section. Removes non-matching spans without mutating
/// persisted fold booleans. Returns `(matched_count, total_count)`.
pub fn filter_inspector_sections(
    tree: &mut UiTree,
    content: UiNodeId,
    start_idx: usize,
    query: &str,
) -> (usize, usize) {
    let Some(children_all) = tree.get(content).map(|n| n.children.clone()) else {
        return (0, 0);
    };
    if start_idx >= children_all.len() {
        return (0, 0);
    }

    let mut spans: Vec<Vec<UiNodeId>> = Vec::new();
    let mut i = start_idx;
    while i < children_all.len() {
        let mut span = Vec::new();
        let node_id = children_all[i];
        let is_top_sep = tree.get(node_id).is_some_and(|n| n.name.ends_with("::top"));
        if is_top_sep {
            span.push(node_id);
            i += 1;
            if i < children_all.len() {
                span.push(children_all[i]);
                i += 1;
                if i < children_all.len() && is_section_body(tree, children_all[i]) {
                    span.push(children_all[i]);
                    i += 1;
                }
            }
        } else if is_section_header(tree, node_id) {
            span.push(node_id);
            i += 1;
            if i < children_all.len() && is_section_body(tree, children_all[i]) {
                span.push(children_all[i]);
                i += 1;
            }
        } else {
            span.push(node_id);
            i += 1;
        }
        spans.push(span);
    }

    let total = spans.len();
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_ascii_lowercase())
        .collect();
    if words.is_empty() {
        return (total, total);
    }

    let mut kept = children_all[..start_idx].to_vec();
    let mut matched = 0usize;
    for span in spans {
        if span_matches(tree, &span, &words) {
            matched += 1;
            kept.extend(span);
        }
    }
    tree.retain_children(content, &kept);
    (matched, total)
}

fn is_section_header(tree: &UiTree, id: UiNodeId) -> bool {
    let Some(n) = tree.get(id) else { return false };
    matches!(n.kind, WidgetKind::Button { .. })
        && (n.name.starts_with("Fold_") || n.name.starts_with("Comp_") || n.name.ends_with("FoldComponent"))
}

fn is_section_body(tree: &UiTree, id: UiNodeId) -> bool {
    let Some(n) = tree.get(id) else { return false };
    !n.name.ends_with("::top")
        && !is_section_header(tree, id)
        && matches!(n.kind, WidgetKind::Panel)
}

fn span_matches(tree: &UiTree, span: &[UiNodeId], words: &[String]) -> bool {
    let mut haystack = String::new();
    let mut stack: Vec<UiNodeId> = span.to_vec();
    while let Some(id) = stack.pop() {
        let Some(node) = tree.get(id) else { continue };
        haystack.push(' ');
        haystack.push_str(&node.name);
        if let Some(lbl) = &node.accessible_label {
            haystack.push(' ');
            haystack.push_str(lbl);
        }
        if let WidgetKind::Label { text, .. } = &node.kind {
            haystack.push(' ');
            haystack.push_str(text);
        }
        for &c in &node.children {
            stack.push(c);
        }
    }
    let lc = haystack.to_ascii_lowercase();
    words.iter().all(|w| lc.contains(w))
}

/// Concise Unity-style 1-line documentation tooltip for built-in components.
pub fn component_help_text(header_or_kind: &str) -> &'static str {
    let key = header_or_kind.trim().to_ascii_lowercase();
    match key.as_str() {
        "transform" => "Defines an entity's local position, rotation, and scale relative to its parent.",
        "recttransform" | "rect transform" => "Controls 2D UI layout anchors, pivot, position, size delta, and rotation.",
        "meshfilter" | "mesh filter" => "Holds a reference to the 3D mesh geometry rendered by Mesh Renderer.",
        "meshrenderer" | "mesh renderer" => "Draws the entity's mesh with shadow, culling, and occlusion settings.",
        "material" => "Configures PBR/Toon surface shading, colors, textures, and alpha blending.",
        "camera" | "camera3d" => "Renders the scene from this viewpoint using perspective or orthographic projection.",
        "directionallight" | "directional light" => "Casts parallel sunlight across the entire scene with cascaded shadows.",
        "pointlight" | "point light" => "Emits omnidirectional light attenuated over the configured range.",
        "spotlight" | "spot light" => "Emits a cone of light with inner/outer angles and optional shadows.",
        "light2d" | "light 2d" => "Illuminates 2D sprites and layers with point, spot, or freeform light.",
        "shadowcaster2d" | "shadow caster 2d" => "Defines an occluder shape that casts 2D shadows from Light 2D.",
        "rigidbody" | "rigidbody3d" | "rigidbody 3d" => "Simulates 3D Newtonian physics, gravity, damping, and velocity constraints.",
        "collider" | "collider3d" | "collider 3d" => "Defines the 3D collision volume, material friction, and trigger mode.",
        "charactercontroller3d" | "character controller 3d" => "Provides kinematic capsule movement with slope and step handling.",
        "rigidbody2d" | "rigidbody 2d" => "Simulates 2D rigid body dynamics, linear/angular damping, and CCD.",
        "collider2d" | "collider 2d" => "Defines the 2D collision shape, sensor flag, and collision layer mask.",
        "compositecollider2d" | "composite collider 2d" => "Merges multiple child 2D colliders into a unified collision geometry.",
        "audiosource" | "audio source" => "Plays audio clips in 2D or 3D spatial space with volume, pitch, and looping.",
        "audiolistener" | "audio listener" => "Captures scene audio from the entity's world position and orientation.",
        "animator" | "animator controller" => "Drives skeletal and property state machines, transitions, and blend trees.",
        "timeline" | "timeline player" => "Plays keyframed transform and property animation tracks over time.",
        "timelinedirector" | "timeline director" => "Coordinates multi-track cutscenes, audio, and entity activation.",
        "skinnedmeshrenderer" | "skinned mesh 3d" => "Deforms a 3D mesh using a bone hierarchy and skeletal pose.",
        "canvas" | "uicanvas" => "Root container that renders and sorts nested 2D UI elements.",
        "canvasscaler" | "canvas scaler" => "Adapts Canvas layout scale across different screen resolutions and DPIs.",
        "canvasgroup" | "canvas group" => "Controls group alpha, interactability, and raycast blocking for child UI.",
        "image" | "uiimage" => "Displays a 2D sprite, color tint, slice/tile mode, or fill progress.",
        "rawimage" | "raw image" | "uirawimage" => "Displays any raw texture or RenderTexture with custom UV rect.",
        "text" | "uitext" => "Renders bitmap or SDF UI text with alignment, wrapping, and rich tags.",
        "button" | "uibutton" => "Interactive UI control triggering click bindings with state color transitions.",
        "slider" | "uislider" => "Draggable range input mapping pointer position to a numeric value.",
        "scrollbar" | "uiscrollbar" => "Proportional bar for scrolling viewports or adjusting offset.",
        "toggle" | "uitoggle" => "Boolean checkbox or radio button switch with optional Toggle Group.",
        "dropdown" | "uidropdown" => "Collapsible menu letting users pick one item from a list of options.",
        "inputfield" | "input field" => "Editable single- or multi-line UI text input control.",
        "progressbar" | "progress bar" | "uiprogressbar" => "Displays smoothed completion progress between min and max bounds.",
        "scrollrect" | "scroll rect" => "Scrollable viewport clipping and panning a larger content RectTransform.",
        "mask" | "uimask" | "rectmask2d" => "Clips child UI elements to this widget's shape or bounding rectangle.",
        "layoutelement" | "layout element" => "Overrides min, preferred, and flexible size hints for parent layouts.",
        "layoutgroup" | "layout group" => "Automatically arranges child RectTransforms in a row, column, or grid.",
        "contentsizefitter" | "content size fitter" => "Resizes this RectTransform to fit its children's preferred size.",
        "aspectratiofitter" | "aspect ratio fitter" => "Constrains this RectTransform to maintain a fixed width-to-height ratio.",
        "spriterenderer" | "sprite renderer" => "Draws a 2D sprite asset with color tint, flips, and sorting order.",
        "particlesystem2d" | "particle system 2d" => "Emits and simulates 2D billboard or flipbook particles.",
        "particlesystem3d" | "particle system 3d" => "Emits and simulates GPU-ready 3D particle effects with modules.",
        "navmeshsurface3d" | "navmesh surface 3d" => "Defines a walkable 3D navigation mesh bake region.",
        "navmeshagent3d" | "navmesh agent 3d" => "Steers an entity along computed 3D NavMesh paths avoiding obstacles.",
        "navmeshlink3d" | "navmesh link 3d" => "Connects disconnected NavMesh regions with a traversable off-mesh link.",
        "navmeshobstacle3d" | "navmesh obstacle 3d" => "Dynamically carves or blocks agents on a 3D NavMesh.",
        "terrain3d" | "terrain 3d" => "Heightfield terrain mesh with splat layers, sculpting, and LOD.",
        "decalprojector" | "decal projector" => "Projects surface texture, roughness, and normal details onto geometry.",
        "reflectionprobe" | "reflection probe 3d" => "Captures local environment cubemap reflections for nearby PBR objects.",
        "lodgroup" | "lod group" => "Swaps mesh detail levels based on screen-space coverage.",
        "script" | "script slot" => "Attaches custom gameplay behavior with serialized inspector fields.",
        _ => "Component attached to this entity. Inspect or edit its serialized properties.",
    }
}

/// Build the Unity Static Flags popover menu entries (`Nothing`, `Everything`, separator, 7 flags).
pub fn build_static_flags_entries(current_mask: Option<u8>) -> Vec<MenuEntry> {
    let flags = me_scene::SceneStaticFlags::ALL_FLAGS;
    let mask = current_mask.unwrap_or(0);
    let all_checked = current_mask == Some(me_scene::SceneStaticFlags::EVERYTHING);
    let none_checked = current_mask == Some(me_scene::SceneStaticFlags::NOTHING);
    let mut entries = Vec::with_capacity(flags.len() + 3);
    entries.push(item_ex("StaticFlag_Nothing", None, "Nothing", "", true, none_checked));
    entries.push(item_ex("StaticFlag_Everything", None, "Everything", "", true, all_checked));
    entries.push(MenuEntry::Separator);
    for (idx, &(bit, label)) in flags.iter().enumerate() {
        let checked = current_mask.is_some() && (mask & bit) != 0;
        entries.push(item_ex(format!("StaticFlag_{idx}"), None, label, "", true, checked));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_section(tree: &mut UiTree, content: UiNodeId, fold_id: &str, title: &str, field_label: &str) {
        let sep = kit::hline(tree, format!("{fold_id}::top"));
        tree.add_child(content, sep);
        let hdr = tree.spawn(fold_id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle::default());
        let lbl = tree.spawn(format!("{fold_id}::lbl"), WidgetKind::Label { text: title.into(), font_size: 12.0 }, UiStyle::default());
        tree.add_child(hdr, lbl);
        tree.add_child(content, hdr);
        let body = tree.spawn(format!("{fold_id}_Body"), WidgetKind::Panel, UiStyle::default());
        let f = tree.spawn(format!("{fold_id}::field"), WidgetKind::Label { text: field_label.into(), font_size: 11.0 }, UiStyle::default());
        tree.add_child(body, f);
        tree.add_child(content, body);
    }

    #[test]
    fn filter_sections_exact_multiword_none_and_empty() {
        let build = || {
            let mut tree = UiTree::new();
            let content = tree.spawn("Content", WidgetKind::Panel, UiStyle::default());
            add_section(&mut tree, content, "Fold_Transform", "Transform", "Position");
            add_section(&mut tree, content, "Fold_PointLight", "Point Light", "Intensity Range");
            add_section(&mut tree, content, "Fold_Audio", "Audio Source", "Volume Pitch");
            (tree, content)
        };

        let (mut t, c) = build();
        assert_eq!(filter_inspector_sections(&mut t, c, 0, ""), (3, 3));
        assert_eq!(t.get(c).unwrap().children.len(), 9);

        let (mut t, c) = build();
        assert_eq!(filter_inspector_sections(&mut t, c, 0, "point range"), (1, 3));
        assert_eq!(t.get(c).unwrap().children.len(), 3);

        let (mut t, c) = build();
        assert_eq!(filter_inspector_sections(&mut t, c, 0, "pitch"), (1, 3));

        let (mut t, c) = build();
        assert_eq!(filter_inspector_sections(&mut t, c, 0, "doesnotexist"), (0, 3));
        assert!(t.get(c).unwrap().children.is_empty());
    }

    #[test]
    fn help_text_and_static_flags_menu() {
        use me_scene::SceneStaticFlags;
        assert!(component_help_text("Transform").contains("position"));
        assert!(component_help_text("Audio Source").contains("audio"));
        assert!(component_help_text("UnknownCustomThing").contains("Component"));

        let mask = SceneStaticFlags::BATCHING_STATIC
            | SceneStaticFlags::NAVIGATION_STATIC
            | SceneStaticFlags::OCCLUDEE_STATIC;
        let entries = build_static_flags_entries(Some(mask));
        assert_eq!(entries.len(), 10); // Nothing, Everything, Sep, 7 flags
        let checked_labels: Vec<&str> = entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item { label, checked: true, .. } => Some(label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(checked_labels, vec!["Batching Static", "Navigation Static", "Occludee Static"]);
    }

    #[test]
    fn filter_sections_syncs_layout_height_and_preserves_header_in_both_engines() {
        for mut tree in [UiTree::new(), UiTree::new_reusing_layout()] {
            let content = tree.spawn("Content", WidgetKind::Panel, UiStyle {
                direction: FlexDir::Column,
                width: Some(300.0),
                gap: 0.0,
                ..Default::default()
            });
            let header = tree.spawn("InspNameRow", WidgetKind::Panel, UiStyle {
                height: Some(34.0),
                flex_shrink: 0.0,
                ..Default::default()
            });
            tree.add_child(content, header);

            for (fold_id, title, field_label, body_h) in [
                ("Fold_Transform", "Transform", "Position", 60.0),
                ("Fold_PointLight", "Point Light", "Intensity Range", 50.0),
                ("Fold_Audio", "Audio Source", "Volume Pitch", 80.0),
            ] {
                let sep = tree.spawn(format!("{fold_id}::top"), WidgetKind::Panel, UiStyle { height: Some(1.0), flex_shrink: 0.0, ..Default::default() });
                tree.add_child(content, sep);
                let hdr = tree.spawn(fold_id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle { height: Some(24.0), flex_shrink: 0.0, ..Default::default() });
                let lbl = tree.spawn(format!("{fold_id}::lbl"), WidgetKind::Label { text: title.into(), font_size: 12.0 }, UiStyle::default());
                tree.add_child(hdr, lbl);
                tree.add_child(content, hdr);
                let body = tree.spawn(format!("{fold_id}_Body"), WidgetKind::Panel, UiStyle { height: Some(body_h), flex_shrink: 0.0, ..Default::default() });
                let f = tree.spawn(format!("{fold_id}::field"), WidgetKind::Label { text: field_label.into(), font_size: 11.0 }, UiStyle::default());
                tree.add_child(body, f);
                tree.add_child(content, body);
            }

            tree.set_root(content);
            assert_eq!(filter_inspector_sections(&mut tree, content, 1, "point range"), (1, 3));
            tree.compute_layout(300.0, 600.0);

            // Header preserved at index 0, matched section immediately follows with zero gap.
            let children = &tree.get(content).unwrap().children;
            assert_eq!(children.len(), 4);
            assert_eq!(tree.get(children[0]).unwrap().name, "InspNameRow");
            let expected_h = 34.0 + 1.0 + 24.0 + 50.0;
            let actual_h = tree.get(content).unwrap().computed_rect.height;
            assert!((actual_h - expected_h).abs() < 1e-3, "expected {expected_h}, got {actual_h}");

            // Unmatched query keeps Entity Header only and drops detached section height completely.
            assert_eq!(filter_inspector_sections(&mut tree, content, 1, "zzz_no_match"), (0, 1));
            tree.compute_layout(300.0, 600.0);
            assert_eq!(tree.get(content).unwrap().children.len(), 1);
            assert!((tree.get(content).unwrap().computed_rect.height - 34.0).abs() < 1e-3);
        }
    }
}
