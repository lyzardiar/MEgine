use crate::{insp_widgets, kit, state::EditorState, theme_ext::pk};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

mod focus;
pub(crate) mod leave;
pub(crate) use focus::{State, attach_hint, begin_frame, clamp_scroll, capture_input, editing, escape, key, pointer, register, scroll, title, unchanged_input};

pub(crate) const NARROW: f32 = 260.0;
pub(crate) const ROW: f32 = 24.0;
pub(crate) const LIST_ROW: f32 = 22.0;
pub(crate) const HEADER: f32 = 28.0;

pub(crate) const ASSET_SCROLL: [&str; 3] = ["SpriteAtlasInspector", "SpriteImporter", "TileAssetInspector"];
pub(crate) const SLICE_LIST: &str = "SpriteSliceList";
pub(crate) const SLICE_PROPERTIES: &str = "SpriteSliceProperties";
pub(crate) const SCROLLS: [(&str, &str); 5] = [
    (ASSET_SCROLL[0], "SpriteAtlasBody"), (ASSET_SCROLL[1], "SpriteImporterBody"), (ASSET_SCROLL[2], "TileAssetInspectorBody"),
    (SLICE_LIST, "SpriteSliceListContent"), (SLICE_PROPERTIES, "SpriteSlicePropertyContent"),
];

pub(crate) fn action_enabled(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, enabled: bool) {
    let name = if enabled { id.to_owned() } else { format!("{id}::disabled") };
    let button = kit::text_btn(tree, state, &name, None, label, false, ROW, true, false, if enabled { pk::TEXT } else { pk::DIM });
    tree.add_child(parent, button);
}

pub(crate) fn content(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, name: &str, width: f32, scroll: f32, pad: f32) -> UiNodeId {
    let content = tree.spawn(name, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), pad: Some([pad, 4.0, pad, 6.0]), gap: 3.0, absolute_pos: Some([0.0, -scroll]), ..Default::default() });
    tree.add_child(parent, content);
    if let Some(index) = SCROLLS.iter().position(|(_, body)| *body == name) {
        let mut pairs = state.sprite_ui.scroll_pairs.get();
        pairs[index].get_or_insert((parent, content));
        state.sprite_ui.scroll_pairs.set(pairs);
    }
    content
}

pub(crate) fn inner_width(tree: &UiTree, parent: UiNodeId) -> f32 {
    let mut id = parent;
    let mut padding = 0.0;
    while let Some(node) = tree.get(id) {
        let [left, _, right, _] = node.style.padding_sides();
        padding += left + right;
        if let Some(width) = node.style.width { return (width - padding).max(1.0); }
        let Some(parent) = node.parent else { break };
        id = parent;
    }
    f32::INFINITY
}

pub(crate) fn property_row(tree: &mut UiTree, parent: UiNodeId, name: &str, title: &str) -> UiNodeId {
    let panel_width = insp_widgets::inspector_available_width(tree, parent);
    insp_widgets::compact_inspector_section(tree, parent, panel_width);
    let width = inner_width(tree, parent);
    let label_width = if width < NARROW { 72.0 } else { 96.0 };
    let stacked = width < NARROW && kit::measure(title, 12.0, FontKind::Sans) > label_width;
    let row = if stacked {
        tree.spawn(name, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, height: Some(42.0), gap: 1.0, flex_shrink: 0.0, ..Default::default() })
    } else { kit::row(tree, name, ROW, 5.0, [0.0; 2]) };
    let label = kit::text(tree, format!("{name}::lbl"), title, 12.0, pk::TEXT, FontKind::Sans, (!stacked).then_some(label_width));
    if stacked {
        let style = tree.get(label).unwrap().style;
        tree.set_style(label, UiStyle { width: None, height: Some(17.0), ..style });
    }
    tree.add_child(row, label);
    tree.add_child(parent, row);
    row
}

pub(crate) fn buttons(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, name: &str, width: f32, buttons: &[(&str, &str)]) {
    buttons_enabled(tree, state, parent, name, width, buttons.iter().map(|&(id, label)| (id, label, true)));
}

pub(crate) fn buttons_enabled<'a>(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, name: &str, width: f32, buttons: impl IntoIterator<Item = (&'a str, &'a str, bool)>) {
    let mut row = kit::row(tree, name, ROW, 3.0, [0.0; 2]);
    tree.add_child(parent, row);
    let mut used = 0.0;
    for (id, label, enabled) in buttons {
        let id = if enabled { id.to_owned() } else { format!("{id}::disabled") };
        let button = kit::text_btn(tree, state, &id, None, label, false, ROW, true, false, if enabled { pk::TEXT } else { pk::DIM });
        let style = tree.get(button).unwrap().style;
        let button_width = style.width.unwrap().min(width);
        if used > 0.0 && used + 3.0 + button_width > width {
            row = kit::row(tree, format!("{name}::next"), ROW, 3.0, [0.0; 2]);
            tree.add_child(parent, row);
            used = 0.0;
        }
        tree.set_style(button, UiStyle { width: Some(button_width), ..style });
        used += button_width + if used == 0.0 { 0.0 } else { 3.0 };
        tree.add_child(row, button);
    }
}

pub(crate) fn message(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let width = inner_width(tree, parent);
    crate::canvas_binding_ui::wrapped_label(tree, parent, id, value, color, width);
}

pub(crate) fn error(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str) {
    let group = tree.spawn(format!("{id}::message"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 4.0, flex_shrink: 0.0, ..Default::default() });
    let icon = kit::icon(tree, format!("{id}::warning"), me_ui::icons::lucide::TRIANGLE_ALERT, 12.0, pk::WARN);
    let lines = tree.spawn(format!("{id}::lines"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some((inner_width(tree, parent) - 18.0).max(1.0)), ..Default::default() });
    tree.add_child(group, icon);
    tree.add_child(group, lines);
    tree.add_child(parent, group);
    message(tree, lines, id, value, pk::WARN);
}

pub(crate) fn hint(state: &EditorState, target: &str, label: &str, path: &std::path::Path) {
    state.sprite_ui.hints.borrow_mut().insert(target.to_owned(), format!("{label}\n{}", state.rel_path(path)));
}
