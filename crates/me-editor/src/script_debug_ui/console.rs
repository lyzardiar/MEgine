use super::{navigation, view};
use crate::{console_panel, inspector_panel::{script_assets, script_console}, kit, state::{ConsoleEntry, EditorState, FocusPanel, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_script::{ScriptLogOrigin, SourceLocation};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

struct Frame { function: String, source: SourceLocation }

fn parsed(text: &str) -> Option<Frame> {
    let text = text.trim().strip_prefix("at ")?;
    let (function, location) = text.split_once(" (").map_or(("", text), |(name, loc)| (name, loc.strip_suffix(')').unwrap_or(loc)));
    let (body, last) = location.rsplit_once(':')?;
    let last = last.parse().ok()?;
    let (path, line, col) = body.rsplit_once(':').and_then(|(path, line)| Some((path, line.parse().ok()?, last))).unwrap_or((body, last, 0));
    if !script_assets::is_script(std::path::Path::new(path)) || line == 0 { return None; }
    Some(Frame { function: function.into(), source: SourceLocation { script_path: path.into(), line, col } })
}

fn frames(origin: &ScriptLogOrigin) -> Vec<Frame> {
    let mut frames = origin.stack_trace.lines().filter_map(parsed).collect::<Vec<_>>();
    let source = origin.source_location.clone().or_else(|| Some(SourceLocation {
        script_path: origin.script_path.clone(), line: origin.line?, col: origin.col.unwrap_or(0),
    }));
    if let Some(source) = source.filter(|source| source.line > 0) && (frames.is_empty() || origin.hook.starts_with("hotReload/")) {
        frames.retain(|frame| frame.source != source);
        frames.insert(0, Frame { function: origin.hook.clone(), source });
    }
    frames
}

fn primary_source(origin: &ScriptLogOrigin) -> Option<SourceLocation> {
    origin.source_location.as_ref().filter(|source| source.line > 0 && navigation::creator_location(&source.script_path)).cloned()
        .or_else(|| frames(origin).into_iter().next().map(|frame| frame.source))
}

fn detail_button(tree: &mut UiTree, state: &EditorState, id: &str, icon: char, label: &str, width: f32, enabled: bool) -> UiNodeId {
    let fill = if enabled && state.hovered == id { pk::TOOLBAR_BTN_HOVER } else { pk::TOOLBAR_BTN };
    let button = view::button(tree, state, id, Some(icon), label, width, 20.0, pk::TEXT, fill, enabled);
    tree.set_style(button, UiStyle {
        fill_color: fill, corner_radius: 2.0, border_width: 1.0, border_color: pk::BTN_BORDER, ..tree.get(button).unwrap().style
    });
    button
}

pub(crate) fn detail_actions(tree: &mut UiTree, app: &App, state: &EditorState, row: UiNodeId, entry: &ConsoleEntry, width: f32) {
    let Some(origin) = &entry.origin else {
        let compact = width < 280.0;
        let button = detail_button(tree, state, "ConsoleDetailCopyBtn", ic::COPY,
            if compact { "" } else { "Copy Message" }, if compact { 22.0 } else { 112.0 }, true);
        tree.get_mut(button).unwrap().accessible_label = Some("Copy Message (Ctrl+C)".into());
        tree.add_child(row, button);
        return;
    };
    let top = primary_source(origin);
    let compact = width < 640.0;
    let narrow = width < 440.0;
    let ide = top.as_ref().map_or_else(|| "IDE".into(), |source| if compact { format!("IDE :{}", source.line) }
        else if source.col == 0 { format!("VS Code :{}:?", source.line) }
        else { format!("VS Code :{}:{}", source.line, source.col) });
    let paused = state.code.debugger.paused.is_some();
    let target_exists = top.as_ref().is_some_and(|source| navigation::navigable_source(state, &source.script_path).is_some());
    let actions = [
        ("ConsoleOpenIdeBtn", ic::FILE_CODE_2, ide.as_str(), target_exists),
        ("ConsoleSelectOriginBtn", ic::CROSSHAIR, if compact { "Entity" } else { "Select Entity" }, !paused && script_console::can_select(app, entry)),
        ("ConsoleLocateScriptBtn", ic::FILE_CODE_2, if compact { "Asset" } else { "Locate Script" }, !paused && script_console::locatable_script(state, origin).is_some()),
        ("ConsoleCopyStackBtn", ic::COPY, if compact { "Copy" } else { "Copy Stack" }, true),
    ];
    for (id, icon, label, enabled) in actions {
        let w = if narrow { 22.0 } else { kit::measure(label, 11.0, FontKind::SansSemibold) + 25.0 };
        let button = detail_button(tree, state, id, icon, if narrow { "" } else { label }, w, enabled);
        tree.get_mut(button).unwrap().accessible_label = Some(match id {
            "ConsoleOpenIdeBtn" => "Open source in VS Code",
            "ConsoleSelectOriginBtn" => "Select Entity",
            "ConsoleLocateScriptBtn" => "Locate Script",
            _ => "Copy Stack",
        }.into());
        tree.add_child(row, button);
    }
}

pub(crate) fn build_stack_rows(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, entry: &ConsoleEntry, width: f32, height: f32) -> bool {
    let Some(origin) = &entry.origin else { return false };
    let frames = frames(origin);
    if frames.is_empty() { return false; }
    let width = (width - 24.0).max(22.0);
    let message = kit::text(tree, "ConsoleDetail::message", entry.message.lines().next().unwrap_or(""), 10.5, pk::HI, FontKind::Mono, Some(width));
    if height <= 62.0 { tree.set_style(message, UiStyle { height: Some(13.0), ..tree.get(message).unwrap().style }); }
    tree.add_child(parent, message);
    let count = (((height - 49.0) / 18.0).floor() as usize).max(1);
    let list = tree.spawn("ConsoleStackList", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(18.0 * count as f32), clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    let skip = state.script_ui.console_detail_scroll.min(frames.len().saturating_sub(1));
    for (index, frame) in frames.iter().enumerate().skip(skip).take(count) {
        let id = format!("ConsoleStackRow_{index}");
        let source = &frame.source;
        let exists = navigation::navigable_source(state, &source.script_path);
        let path = exists.as_ref().map_or(source.script_path.as_str(), |(_, path)| path.as_str());
        let (loc, tint) = if source.col == 0 && path.to_ascii_lowercase().ends_with(".ts") { (format!("{path}:{} (col ?)  [SourceMap fallback]", source.line), pk::WARN) }
            else if source.col == 0 { (format!("{path}:{} (col ?)", source.line), pk::IC_CANVAS) }
            else { (format!("{path}:{}:{}", source.line, source.col), if exists.is_some() { pk::IC_CANVAS } else { pk::MUTED }) };
        let label = if frame.function.is_empty() { loc } else { format!("at {} ({loc})", frame.function) };
        let label = if exists.is_none() { format!("Source file missing · {label}") } else { label };
        let node = view::button(tree, state, &id, Some(ic::CORNER_DOWN_RIGHT), &label, width, 18.0, tint, pk::CLEAR, exists.is_some());
        if let Some(label) = tree.get(node).and_then(|node| node.children.last()).copied() {
            tree.set_style(label, UiStyle { font: FontKind::Mono, font_size: 10.5, ..tree.get(label).unwrap().style });
        }
        tree.add_child(list, node);
    }
    tree.add_child(parent, list);
    true
}

pub(crate) fn stack_count(entry: &ConsoleEntry) -> Option<usize> {
    let len = frames(entry.origin.as_ref()?).len();
    (len > 0).then_some(len)
}

pub(crate) fn jump_command(state: &mut EditorState, id: &str, alt_double: bool) -> bool {
    jump_command_with(state, id, alt_double, navigation::open_source)
}

pub(crate) fn jump_command_with(state: &mut EditorState, id: &str, alt_double: bool, open: impl FnOnce(&mut EditorState, &SourceLocation)) -> bool {
    let index = if id == "ConsoleOpenIdeBtn" || alt_double && id.starts_with("ConsoleRow_") { None }
        else if let Some(index) = id.strip_prefix("ConsoleStackRow_").and_then(|s| s.parse().ok()) { Some(index) }
        else { return false };
    let entry = if alt_double && let Some(row) = id.strip_prefix("ConsoleRow_").and_then(|s| s.parse().ok()) {
        if !console_panel::select_row(state, row) { return true; }
        state.console_selected.and_then(|i| state.console_logs.get(i))
    } else { console_panel::detail_entry(state) };
    if let Some(origin) = entry.and_then(|entry| entry.origin.as_ref()) {
        let source = match index {
            Some(index) => frames(origin).into_iter().nth(index).map(|frame| frame.source),
            None => primary_source(origin),
        };
        if let Some(source) = source { open(state, &source); }
    }
    true
}

pub(super) fn pause_click(state: &mut EditorState, id: &str) -> bool {
    if console_panel::view_command(state, id) { return true; }
    match id {
        "ConsoleSearchInput" => { state.focus_panel = FocusPanel::Console; state.focused_input = FocusedInput::ConsoleSearch; }
        _ => {
            let Some(index) = id.strip_prefix("ConsoleRow_").and_then(|s| s.parse().ok()) else { return false };
            console_panel::select_row(state, index);
        }
    }
    true
}

pub(super) fn paused_context(tree: &UiTree, state: &mut EditorState, xy: [f32; 2]) {
    if crate::controls_ctx::region_at(tree, xy[0], xy[1], &["ConsoleBody"]).is_some() {
        let name = crate::controls_ctx::hover_name(tree, xy[0], xy[1]);
        console_panel::context_menu(state, &name, xy);
    } else if state.open_menu == crate::state::OpenMenu::ConsoleContext { state.close_menus(); }
}

pub(crate) fn paused_wheel(tree: &UiTree, state: &mut EditorState, xy: [f32; 2], lines: f32) {
    match crate::controls_ctx::region_at(tree, xy[0], xy[1], &["ConsoleDetailPane", "ConsoleBody"]).as_deref() {
        Some("ConsoleDetailPane") => console_panel::scroll_detail(state, lines),
        Some("ConsoleBody") => console_panel::scroll_list(state, lines),
        _ => {}
    }
}
