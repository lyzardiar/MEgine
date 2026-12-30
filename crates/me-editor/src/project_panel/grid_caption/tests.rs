use super::*;
use crate::project_panel::{build_project_body, tests::stage, ZOOM_MIN};
use crate::state::EditorState;
use me_ui::{UiTree, WidgetKind};

fn pixels(value: &str) -> f32 { kit::measure(value, FONT_SIZE, FontKind::Sans) }

#[test]
fn project_grid_caption_keeps_fitting_names_and_distinct_numeric_or_typed_tails() {
    let name = "Token_00001.png";
    assert_eq!(fit(name, pixels(name), pixels), name);
    assert_eq!(fit(name, pixels("Token_00001"), pixels), "Token_00001");
    for (file, tail) in [
        ("MuchLongerSharedPrefix_00001.PNG", "00001"),
        ("MuchLongerSharedPrefix_00042.jpeg", "00042"),
        ("MuchLongerSharedPrefix_燃烧.png", "燃烧"),
        ("MuchLongerSharedPrefix_冻结.png", "冻结"),
        ("MuchLongerSharedPrefix.prefab.ron", "prefab"),
        ("MuchLongerSharedPrefix.mscene.ron", "mscene"),
    ] {
        let width = pixels("MuchLo…mscene").max(pixels("MuchLo…00042"));
        let shown = fit(file, width, pixels);
        assert!(shown.starts_with('M') && shown.contains('…') && shown.ends_with(tail), "{file} -> {shown}");
        assert!(pixels(&shown) <= width);
    }
}

#[test]
fn project_grid_caption_truncates_only_at_grapheme_boundaries() {
    // Deterministic one-cell widths isolate cutting from platform fallback fonts.
    let width = |s: &str| s.graphemes(true).count() as f32;
    let source = "👨‍👩‍👧‍👦e\u{301}序列动画后缀🇨🇳.png";
    let shown = fit(source, 5.0, width);
    assert_eq!(shown, "👨‍👩‍👧‍👦e\u{301}…缀🇨🇳");
}

#[test]
fn project_grid_caption_warm_frames_reuse_labels_and_scrolling_bounds_storage() {
    let mut cache = Captions::default();
    let name = "A_very_long_asset_name_00001.jpeg";
    let first = cache.label(name, 76, pixels);
    for _ in 0..100 {
        assert_eq!(cache.label(name, 76, |_| panic!("warm tile shaped again")), first);
    }
    assert_eq!(cache.label(name, 1000, pixels), name);
    for i in 0..(CAPACITY * 2 + 1) {
        cache.label(&format!("asset-{i}"), 76, |_| 12.0);
        assert!(cache.labels.len() <= CAPACITY);
    }
}

#[test]
fn project_grid_caption_real_tile_keeps_accessible_name_search_and_rename() {
    let dir = stage();
    let root = dir.path().join("assets");
    let name = "Token_With_A_Long_Shared_Prefix_00042.png";
    let path = root.join(name);
    std::fs::write(&path, []).unwrap();
    let mut state = EditorState::for_project(dir.path().into(), root);
    state.project_zoom = 64.0;
    state.project_search = name.into();
    let build = |state: &EditorState| {
        let mut tree = UiTree::new();
        let body = build_project_body(&mut tree, state, 900.0, 280.0);
        tree.set_root(body);
        tree.compute_layout(900.0, 280.0);
        tree
    };
    let grid = build(&state);
    let node = |id: &str| grid.iter().find(|(_, n)| n.name == id).unwrap().1;
    assert_eq!(node("ProjItem_0").accessible_label.as_deref(), Some(name));
    let label = node("ProjItem_0::lbl");
    assert!(matches!(&label.kind, WidgetKind::Label { text, .. }
        if text.contains('…') && text.ends_with("00042") && pixels(text) <= label.computed_rect.width));
    assert_eq!(crate::canvas_ops::project_drag_asset(&state, "ProjItem_0").unwrap().path, path);

    state.project_zoom = ZOOM_MIN;
    let list = build(&state);
    assert!(list.iter().any(|(_, n)| n.name == "ProjItem_0::lbl"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text == name.strip_suffix(".png").unwrap())));
    state.project_zoom = 64.0;
    state.selected_asset = Some(path);
    state.begin_rename_selected_asset();
    let edit = build(&state);
    assert!(edit.iter().any(|(_, n)| n.name == "ProjRenameInput::value"
        && matches!(&n.kind, WidgetKind::TextInput { value, .. } if value == name)));
}
