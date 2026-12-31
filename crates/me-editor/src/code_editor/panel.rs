use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic, text_edit::TextEditDisplay};
use std::cell::Cell;

use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::{hex, pk}};
use super::{Document, Field, explorer};

mod overlays;
mod review;
mod text;

pub(super) use text::{LINE, cell};

const EDITOR: [f32; 4] = hex(0x252526);
const BAR: [f32; 4] = hex(0x303031);
const BORDER: [f32; 4] = hex(0x3C3C3D);
const TABS: f32 = 30.0;
const TOOLS: f32 = 32.0;
const STATUS: f32 = 24.0;
const SEARCH: f32 = 30.0;

pub(super) fn build(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("CodeEditor", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(w), height: Some(h), flex_shrink: 0.0, gap: 0.0, corner_radius: 0.0,
        fill_color: EDITOR, clip_children: true, ..Default::default()
    });
    let layout = state.code.explorer.layout(w);
    let rail = explorer::rail(tree, state, layout, h);
    tree.add_child(root, rail);
    let sidebar = (layout.docked() || layout.overlay() && !state.code.close && !state.code.reload).then(|| explorer::build(tree, state, layout, h));
    if let Some((pane, _)) = sidebar.filter(|_| layout.docked()) { tree.add_child(root, pane); }
    let editor = build_document(tree, state, layout.editor, h, sidebar.is_some());
    tree.add_child(root, editor);
    if let Some((pane, hint)) = sidebar {
        if layout.overlay() { tree.add_child(root, pane); }
        if let Some(hint) = hint { tree.add_child(root, hint); }
    }
    root
}

fn build_document(tree: &mut UiTree, state: &EditorState, w: f32, h: f32, explorer_visible: bool) -> UiNodeId {
    let root = tree.spawn("CodeDocument", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), flex_shrink: 0.0, gap: 0.0, corner_radius: 0.0,
        fill_color: EDITOR, clip_children: true, ..Default::default()
    });
    let code = &state.code;
    let Some(doc) = code.docs.get(code.active) else {
        code.viewport.set((1, 1));
        let empty = strip(tree, "CodeEmpty", TOOLS, 10.0);
        let idle = code.status.is_empty();
        if !explorer_visible {
            let button = kit::text_btn(tree, state, explorer::OPEN_EMPTY, Some(ic::FILES), "Open Explorer", false, 23.0, true, false, pk::HI);
            tree.get_mut(button).unwrap().accessible_label = Some("Open Explorer".into());
            tree.add_child(empty, button);
        }
        if !idle || explorer_visible {
            let message = if idle { "Choose a file in Explorer." } else { &code.status };
            let title = kit::text_grow(tree, "CodeEmpty::label", message, 12.0, if idle { pk::MUTED } else { pk::WARN }, FontKind::Sans);
            tree.add_child(empty, title);
        }
        tree.add_child(root, empty);
        return root;
    };
    add_tabs(tree, root, state, w);
    if let Some(change) = super::assistant::current(state) {
        review::add(tree, root, state, change, doc, w, h);
        return root;
    }
    add_tools(tree, root, state, doc, w);
    let search_h = if code.field == Field::Rename { add_rename(tree, root, state, w) } else if code.search { add_search(tree, root, state, w) } else { 0.0 };
    let diagnostics = code.diagnostics.borrow().visible();
    let diagnostics_h = if diagnostics { super::diagnostics::HEIGHT } else { 0.0 };
    if diagnostics { super::diagnostics::build(tree, root, state, w); }
    let body_h = (h - TABS - TOOLS - STATUS - search_h - diagnostics_h).max(0.0);
    let anchor = text::add(tree, root, state, doc, w, body_h);
    add_status(tree, root, state, doc, w);
    if code.close || code.reload {
        overlays::confirm(tree, root, state, doc, w, h);
    } else if let Some([x, y]) = anchor.filter(|_| !code.items.is_empty()) {
        overlays::completion(tree, root, state, w, TABS + TOOLS + search_h + diagnostics_h, body_h, x, y);
    }
    root
}

fn strip(tree: &mut UiTree, name: &str, height: f32, pad: f32) -> UiNodeId {
    let row = kit::row(tree, name, height, 4.0, [pad; 2]);
    let style = &mut tree.get_mut(row).unwrap().style;
    style.fill_color = BAR;
    style.clip_children = true;
    row
}

fn add_tabs(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32) {
    let code = &state.code;
    let bar = strip(tree, "CodeTabs", TABS, 4.0);
    tree.get_mut(bar).unwrap().style.fill_color = pk::TAB_BAR;
    let fits = 104.0 * code.docs.len() as f32 + 4.0 <= w;
    let arrows_w = if fits { 0.0 } else { 48.0_f32.min(w / 3.0) };
    let room = (w - arrows_w - 8.0).max(1.0);
    let count = if fits { code.docs.len() } else { ((room / 104.0).floor() as usize).clamp(1, code.docs.len()) };
    let first = code.active.saturating_sub(count / 2).min(code.docs.len() - count);
    let tab_w = ((room - 4.0 * count.saturating_sub(1) as f32) / count as f32).clamp(1.0, 188.0);
    if !fits {
        let prev = icon_button(tree, state, "CodeTabPrev", ic::ARROW_LEFT, "Previous tab", (arrows_w * 0.5 - 4.0).max(1.0), false, pk::MUTED);
        tree.add_child(bar, prev);
    }
    let show_close = tab_w >= 64.0;
    for i in first..first + count {
        let doc = &code.docs[i];
        let active = i == code.active;
        let id = format!("CodeTab_{i}");
        let tab = tree.spawn(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Row, width: Some(tab_w), height: Some(TABS - 3.0), flex_shrink: 0.0,
            gap: 4.0, pad: Some([7.0, 0.0, if show_close { 4.0 } else { 7.0 }, 0.0]), align_items: Some(Align::Center), corner_radius: 3.0,
            fill_color: if active { BAR } else if state.hovered == id { pk::HOVER } else { pk::CLEAR },
            clip_children: true, ..Default::default()
        });
        tree.get_mut(tab).unwrap().accessible_label = Some(if doc.dirty() { format!("{} (unsaved)", doc.relative) } else { doc.relative.clone() });
        if active { mark(tree, tab, format!("{id}::active"), [0.0, 0.0, tab_w, 2.0], pk::ACCENT); }
        if tab_w >= 118.0 {
            let icon = kit::icon(tree, format!("{id}::icon"), ic::FILE_CODE_2, 13.0, if active { pk::ACCENT } else { pk::MUTED });
            tree.add_child(tab, icon);
        }
        let label = kit::text_grow(tree, format!("{id}::name"), &doc.name, 12.0, if active { pk::HI } else { pk::MUTED }, FontKind::Sans);
        tree.add_child(tab, label);
        if doc.dirty() {
            let dot = tree.spawn(format!("{id}::dirty"), WidgetKind::Panel, UiStyle {
                width: Some(5.0), height: Some(5.0), flex_shrink: 0.0, corner_radius: 3.0, fill_color: pk::WARN, hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(tab, dot);
        }
        if show_close {
            let close = kit::icon_btn(tree, state, &format!("CodeTabClose_{i}"), ic::X, 16.0, 10.5, false, pk::MUTED);
            tree.get_mut(close).unwrap().accessible_label = Some(format!("Close {}", doc.relative));
            tree.add_child(tab, close);
        }
        tree.add_child(bar, tab);
    }
    if !fits {
        let next = icon_button(tree, state, "CodeTabNext", ic::ARROW_RIGHT, "Next tab", (arrows_w * 0.5 - 4.0).max(1.0), false, pk::MUTED);
        tree.add_child(bar, next);
    }
    tree.add_child(root, bar);
}

fn add_tools(tree: &mut UiTree, root: UiNodeId, state: &EditorState, doc: &Document, w: f32) {
    let script = super::language::script(&doc.ext);
    let compact = w < if script { 920.0 } else { 510.0 };
    let tools = strip(tree, "CodeToolbar", TOOLS, if compact { 5.0 } else { 8.0 });
    if w >= if script { 365.0 } else { 285.0 } {
        let path = kit::text_grow(tree, "CodePath", &doc.relative, 11.0, pk::MUTED, FontKind::Sans);
        tree.get_mut(path).unwrap().accessible_label = Some(doc.relative.clone());
        tree.add_child(tools, path);
    }
    let actions = [
        ("CodeSave", ic::SAVE, "Save", "Save (Ctrl+S)", false),
        ("CodeExternal", ic::MAXIMIZE_2, "Open External", "Open the saved file. VS Code opens its MEgine project when available.", false),
        ("CodeReload", ic::REFRESH_CW, "Reload", "Reload from disk", false),
        ("CodeFind", ic::SEARCH, "Find", "Find and replace (Ctrl+F)", state.code.search),
        ("CodeCopilot", ic::SPARKLES, "Copilot", "Open Copilot", false),
        ("CodeClose", ic::X, "Close", "Close file", false),
    ];
    let project = [
        ("CodeDefinition", ic::CORNER_DOWN_RIGHT, "Definition", "Find definition (F12)", false),
        ("CodeReferences", ic::LIST, "References", "Find references (Shift+F12)", false),
        ("CodeRename", ic::PENCIL, "Rename", "Preview project rename (F2)", state.code.field == Field::Rename),
        ("CodeTypeScriptCheck", ic::FILE_CODE_2, "Check", "Check project JS/TS (Ctrl+Shift+M)", false),
    ];
    let actions = script.then_some(project).into_iter().flatten().chain(actions);
    let box_w = if script { (w - 46.0) / 10.0 } else { (w - 30.0) / 6.0 }.clamp(1.0, 24.0);
    for (id, glyph, label, description, active) in actions {
        let tint = if id == "CodeCopilot" || active || id == "CodeSave" && doc.dirty() { pk::ACCENT } else { pk::HI };
        let id = if id == "CodeSave" && state.code.close && !state.code.reload { "CodeToolbar::save" } else { id };
        let btn = if compact || id == "CodeClose" {
            icon_button(tree, state, id, glyph, description, box_w, active, tint)
        } else {
            let button = kit::text_btn(tree, state, id, Some(glyph), label, false, 24.0, false, active, tint);
            tree.get_mut(button).unwrap().accessible_label = Some(description.into());
            button
        };
        tree.add_child(tools, btn);
    }
    tree.add_child(root, tools);
}

fn add_rename(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32) -> f32 {
    let row = strip(tree, "CodeRenameBar", SEARCH, 6.0);
    let preview = kit::text_btn(tree, state, "CodeRenamePreview", None, "Preview", false, 22.0, true, false, pk::INFO);
    let width = w - 42.0 - kit::text_btn_width("Preview", false, false);
    search_input(tree, row, state, "CodeRenameInput", Field::Rename, &state.code.rename, "New symbol name", width);
    tree.add_child(row, preview);
    let cancel = icon_button(tree, state, "CodeRenameCancel", ic::X, "Cancel rename", 22.0, false, pk::MUTED);
    tree.add_child(row, cancel);
    tree.add_child(root, row);
    SEARCH
}

fn add_search(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32) -> f32 {
    const BUTTON: f32 = 22.0;
    const GO_INPUT: f32 = 80.0;
    let stacked = w < 650.0;
    let separate_go = w < 350.0;
    let find = strip(tree, "CodeSearch", SEARCH, 6.0);
    let replace = if stacked { strip(tree, "CodeReplaceBar", SEARCH, 6.0) } else { find };
    let go = if separate_go { strip(tree, "CodeGoBar", SEARCH, 6.0) } else { replace };
    let replace_w = ["Replace", "All"].into_iter().map(|s| kit::text_btn_width(s, false, false)).sum::<f32>();
    let room = |controls: f32, gaps: f32| w - 12.0 - controls - 4.0 * gaps;
    let shared = room(4.0 * BUTTON + replace_w + GO_INPUT, 8.0) * 0.5;
    let (find_w, replace_w, go_w) = if separate_go {
        (room(3.0 * BUTTON, 3.0), room(replace_w, 2.0), room(BUTTON, 1.0))
    } else if stacked {
        (room(3.0 * BUTTON, 3.0), room(replace_w + GO_INPUT + BUTTON, 4.0), GO_INPUT)
    } else {
        (shared, shared, GO_INPUT)
    };
    search_input(tree, find, state, "CodeFindInput", Field::Find, &state.code.find, "Find text", find_w);
    for (id, glyph, title) in [("CodePrev", ic::CHEVRON_UP, "Previous match"), ("CodeNext", ic::CHEVRON_DOWN, "Next match")] {
        let button = icon_button(tree, state, id, glyph, title, BUTTON, false, pk::HI);
        tree.add_child(find, button);
    }
    search_input(tree, replace, state, "CodeReplaceInput", Field::Replace, &state.code.replace, "Replace with", replace_w);
    for (id, label, description) in [("CodeReplaceOne", "Replace", "Replace current match"), ("CodeReplaceAll", "All", "Replace all matches")] {
        let button = kit::text_btn(tree, state, id, None, label, false, BUTTON, true, false, pk::HI);
        tree.get_mut(button).unwrap().accessible_label = Some(description.into());
        tree.add_child(replace, button);
    }
    search_input(tree, go, state, "CodeGoInput", Field::Go, &state.code.go, "Line number", go_w);
    let button = icon_button(tree, state, "CodeGo", ic::CORNER_DOWN_RIGHT, "Go to line", BUTTON, false, pk::HI);
    tree.add_child(go, button);
    let button = icon_button(tree, state, "CodeDismiss", ic::X, "Close search", BUTTON, false, pk::MUTED);
    tree.add_child(if stacked { find } else { go }, button);
    tree.add_child(root, find);
    if stacked { tree.add_child(root, replace); }
    if separate_go { tree.add_child(root, go); }
    SEARCH * (1 + usize::from(stacked) + usize::from(separate_go)) as f32
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search_input(tree: &mut UiTree, row: UiNodeId, state: &EditorState, id: &str, field: Field, value: &str, placeholder: &str, width: f32) {
    let focused = state.focused_input == FocusedInput::CodeEditor && state.code.field == field && !state.code.close && !state.code.reload;
    let ime = if focused { state.ime_preedit.as_str() } else { "" };
    let selected = focused && state.code.replace_input;
    let before = if selected && !ime.is_empty() { "" } else { value };
    let start = before.chars().count();
    let caret = start + ime.chars().count();
    let display = TextEditDisplay { text: format!("{before}{ime}"), caret, selection: 0..if selected { start } else { 0 }, preedit: start..caret };
    let input = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(width.max(1.0)), height: Some(23.0), pad: Some([6.0, 0.0, 6.0, 0.0]),
        fill_color: pk::INPUT, border_color: if focused { pk::ACCENT } else { pk::INPUT_BORDER }, border_width: 1.0,
        corner_radius: 3.0, clip_children: true, ..Default::default()
    });
    tree.get_mut(input).unwrap().accessible_label = Some(placeholder.into());
    let content = kit::editable_line(tree, id, placeholder, &display, (width - 14.0).max(1.0), &Cell::new(0.0), focused);
    tree.add_child(input, content);
    tree.add_child(row, input);
}

fn add_status(tree: &mut UiTree, root: UiNodeId, state: &EditorState, doc: &Document, w: f32) {
    let row = strip(tree, "CodeStatus", STATUS, 8.0);
    let (line, col) = doc.buffer.position();
    let status = if !state.code.status.is_empty() { &state.code.status } else if doc.dirty() { "Unsaved changes" } else { "" };
    let label = kit::text_grow(tree, "CodeStatus::message", status, 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(row, label);
    if w >= 300.0 {
        let language = match doc.ext.as_str() {
            "js" | "mjs" => "JavaScript", "ts" => "TypeScript", "rs" => "Rust", "json" => "JSON", "ron" => "RON", "wgsl" => "WGSL", _ => "Plain Text",
        };
        let lang = kit::text(tree, "CodeStatus::language", language, 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(row, lang);
        let divider = kit::vsep(tree, "CodeStatus::divider", 12.0);
        tree.add_child(row, divider);
    }
    let position = format!("Ln {}, Col {}", line + 1, col + 1);
    let cursor = kit::text(tree, "CodeStatus::position", &position, 11.0, pk::TEXT, FontKind::Mono, None);
    tree.add_child(row, cursor);
    tree.add_child(root, row);
}

#[allow(clippy::too_many_arguments)]
fn icon_button(tree: &mut UiTree, state: &EditorState, id: &str, glyph: char, description: &str, size: f32, active: bool, tint: [f32; 4]) -> UiNodeId {
    let node = kit::icon_btn(tree, state, id, glyph, size, 13.0, active, tint);
    let button = tree.get_mut(node).unwrap();
    button.accessible_label = Some(description.into());
    button.style.clip_children = true;
    node
}

fn mark(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, rect: [f32; 4], fill: [f32; 4]) {
    let node = tree.spawn(name, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect[0], rect[1]]), width: Some(rect[2]), height: Some(rect[3]),
        fill_color: fill, corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, node);
}
