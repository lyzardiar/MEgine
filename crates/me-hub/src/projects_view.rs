use crate::{diagnostics_view::LaunchDiagnosticsCard, path_fmt::{clean_error_text, display_path, middle_elide_path, text_width}, shell::*, state::{ProjectRow, State}, templates};
use me_project::{Project, Role, same_directory};
use me_ui::{Align, FlexDir, TextAlign, icons::lucide, UiNodeId, UiStyle, WidgetKind};

const MENU_HEIGHT: f32 = 28.0;
const MENU_GAP: f32 = 4.0;
const MENU_WIDTHS: [f32; 5] = [104.0, 92.0, 96.0, 110.0, 104.0];
const NARROW_PADDING: f32 = 6.0;
const WIDE_PADDING: f32 = 10.0;

fn pane_widths(width: f32) -> (f32, f32) {
    if width < 760.0 { (width, width) }
    else if width < 1040.0 { (width - 56.0 - 256.0, 256.0) }
    else { (width - 192.0 - 320.0, 320.0) }
}

pub fn wraps_toolbar(width: f32) -> bool {
    let narrow = width < 760.0;
    let padding = if narrow { NARROW_PADDING } else { WIDE_PADDING };
    pane_widths(width).0 - 2.0 * padding < 124.0 + 104.0 + 104.0 + 102.0 + 18.0 + if narrow { 71.0 } else { 0.0 }
}

pub fn build(ui: &mut Ui<'_>, parent: UiNodeId, width: f32, height: f32, banner_height: f32) {
    let narrow = width < 760.0;
    let (list_width, detail_width) = pane_widths(width);
    let detail_height = if !narrow { 0.0 } else if ui.state.detail { (height * 0.42).clamp(210.0, 240.0) } else { 30.0 };
    let (padding, gap, heading, row_height) = if narrow { (NARROW_PADDING, 4.0, 18.0, 44.0) } else { (WIDE_PADDING, 5.0, 22.0, 48.0) };
    let inner_width = list_width - 2.0 * padding;
    let split = ui.panel(parent, "HubProjectSplit", UiStyle { direction: if narrow { FlexDir::Column } else { FlexDir::Row }, gap: 0.0, flex_grow: 1.0, clip_children: true, ..Default::default() });
    let list = ui.panel(split, "HubProjectList", UiStyle { flex_grow: 1.0, padding, gap, clip_children: true, fill_color: LIST, ..Default::default() });
    let header = toolbar(ui, list, narrow, wraps_toolbar(width), gap);
    let available = height - 66.0 - banner_height - header - detail_height - 2.0 * padding - if narrow { 36.0 } else { 0.0 };
    let compact_sections = narrow && available < 2.0 * (row_height + heading + 2.0 * gap);
    let section_heading = |group: Option<bool>, recent| group.is_none() || (!compact_sections && group != Some(recent));
    let total = ui.state.visible_rows().count();
    let open_row = ui.state.row_menu.as_ref().and_then(|root| ui.state.visible_rows().enumerate().find(|(_, (_, row))| &row.entry.root == root));
    let open_index = open_row.map(|(index, _)| index);
    let menu_rows = open_row.map(|(_, (recent, _))| menu_rows(inner_width, recent));
    let menu_budget = menu_rows.as_ref().map_or(0.0, |rows| rows.len() as f32 * (MENU_HEIGHT + gap));
    let visible_rows = |offset| {
        let mut remaining = available - gap - menu_budget;
        let mut group = None;
        ui.state.visible_rows().enumerate().skip(offset).take_while(move |(_, (recent, _))| {
            remaining -= row_height + gap;
            if section_heading(group, *recent) { remaining -= heading + gap; }
            group = Some(*recent);
            remaining >= 0.0
        })
    };
    let mut offset = ui.state.offset.min(total.saturating_sub(1));
    let mut rows = visible_rows(offset).collect::<Vec<_>>();
    if let Some(index) = open_index && !rows.iter().any(|(visible, _)| *visible == index) {
        offset = index;
        rows = visible_rows(offset).collect();
    }
    ui.set_project_offset(offset);
    if ui.state.projects_loading {
        ui.label(list, "HubProjectsLoading", "Loading projects…", MUTED, 15.0, 30.0);
    } else if total == 0 && ui.state.snapshot.catalog.pinned_only {
        let any_pinned = ui.state.snapshot.recent.iter().any(|row| row.entry.pinned);
        let message = if any_pinned { "No pinned projects match your search" } else { "No pinned projects yet" };
        ui.label(list, "HubNoMatch", message, TEXT, 15.0, 30.0);
        let actions = ui.row(list, "HubPinnedEmptyActions", Some(30.0), CLEAR);
        if any_pinned { ui.button(actions, "HubClearSearch", "Clear Search", (Some(120.0), 30.0), CARD, true); }
        ui.button(actions, "HubShowAllProjects", "Show All Projects", (Some(130.0), 30.0), CARD, ui.state.state_error.is_none());
    } else if total == 0 && !ui.state.query.is_empty() {
        ui.label(list, "HubNoMatch", &format!("No projects match ‘{}’", ui.state.query), TEXT, 15.0, 30.0);
        ui.button(list, "HubClearSearch", "Clear Search", (Some(120.0), 30.0), CARD, true);
    } else if ui.state.snapshot.recent.is_empty() && ui.state.snapshot.discovered.is_empty() {
        empty(ui, list);
    } else {
        let mixed = compact_sections && rows.first().zip(rows.last()).is_some_and(|(first, last)| first.1.0 != last.1.0);
        let mut group = None;
        for (index, (recent, item)) in rows {
            if section_heading(group, recent) {
                let (id, title) = if mixed { ("HubProjectList::heading", "PROJECTS") }
                    else if recent { ("HubRecent", "RECENT PROJECTS") } else { ("HubDiscovered", "DISCOVERED IN SCAN FOLDERS") };
                ui.label(list, id, title, MUTED, 11.0, heading);
            }
            group = Some(recent);
            project_row(ui, list, item, index, recent, width >= 1040.0, (inner_width, row_height));
            if Some(index) == open_index && let Some(rows) = &menu_rows { row_menu(ui, list, item, index, rows, gap); }
        }
    }

    let pane = ui.panel(split, "HubProjectDetails", UiStyle { width: (!narrow).then_some(detail_width),
        height: narrow.then_some(detail_height), padding: 8.0, pad: (narrow && !ui.state.detail).then_some([8.0, 4.0, 8.0, 5.0]),
        gap: 4.0, flex_shrink: 0.0, clip_children: true, fill_color: DETAIL, ..Default::default() });
    if narrow { ui.button(pane, "HubDetailsToggle", if ui.state.detail { "Project Details  ▾" } else { "Project Details  ▸" }, (None, 21.0), CARD, true); }
    if !narrow || ui.state.detail { details(ui, pane, detail_width - 16.0); }
}

fn toolbar(ui: &mut Ui<'_>, list: UiNodeId, narrow: bool, wrap: bool, gap: f32) -> f32 {
    let mut height = 34.0;
    let tools = ui.row(list, "HubProjectToolbar", Some(34.0), CLEAR);
    ui.input(tools, "HubSearchInput", &ui.state.query, "Search name or path…", FieldStyle { grow: true, invalid: false, enabled: true });
    let checked = ui.state.snapshot.catalog.pinned_only;
    ui.action(tools, "HubPinnedOnly", UiStyle { width: Some(104.0), height: Some(27.0), flex_shrink: 0.0,
        corner_radius: 3.0, fill_color: if checked { SELECTED } else { CARD }, text_color: TEXT, ..Default::default() },
        !ui.state.projects_loading && ui.state.state_error.is_none(), WidgetKind::Toggle { label: "Pinned Only".into(), checked });
    let commands = if wrap {
        height += 30.0 + gap;
        ui.row(list, "HubProjectToolbarCommands", Some(30.0), CLEAR)
    } else { tools };
    if narrow || wrap { ui.button(commands, "HubRefreshBtn", "Refresh", (Some(65.0), 27.0), CARD, true); }
    ui.button(commands, "HubAddBtn", "Add Existing ▾", (Some(104.0), 27.0), CARD, ui.state.state_error.is_none());
    ui.button(commands, "HubNewProjectBtn", "+ New Project", (Some(102.0), 27.0), PINK, ui.state.state_error.is_none());
    if ui.state.add_menu {
        let menu = ui.row(list, "HubAddMenu", Some(30.0), DETAIL);
        ui.button(menu, "HubAddFolder", "Add Project Folder…", (Some(138.0), 26.0), CARD, true);
        ui.button(menu, "HubAddManifest", "Add meproject.ron…", (Some(148.0), 26.0), CARD, true);
        ui.focus_after_add_menu();
        height += 30.0 + gap;
    }
    height
}

fn empty(ui: &mut Ui<'_>, list: UiNodeId) {
    let available = ui.state.state_error.is_none();
    let card = ui.panel(list, "HubEmpty", UiStyle { padding: 8.0, gap: 5.0, fill_color: DETAIL, ..Default::default() });
    ui.label(card, "HubEmpty::heading", "No Recent Projects Yet", TEXT, 16.0, 26.0);
    ui.label(card, "HubEmpty::description", "Choose a starter or playable sample, or add an existing project.", MUTED, 11.0, 24.0);
    let buttons = ui.row(card, "HubEmpty::actions", Some(30.0), CLEAR);
    ui.button(buttons, "HubEmptyNewBtn", "+ New Project", (Some(105.0), 28.0), PINK, available);
    ui.button(buttons, "HubEmptyAddBtn", "Add Existing Folder…", (Some(140.0), 28.0), CARD, available);
    ui.button(card, "HubEmptyScanBtn", "Configure Scan Folders…", (Some(166.0), 28.0), CARD, available);
}

fn project_row(ui: &mut Ui<'_>, list: UiNodeId, item: &ProjectRow, index: usize, recent: bool, wide: bool, (width, row_height): (f32, f32)) {
    let selected = ui.state.selected.as_ref() == Some(&item.entry.root);
    let id = format!("ProjRow_{index}");
    ui.bind_project_row(index, item.entry.root.clone());
    let row = ui.action(list, &id, UiStyle { direction: FlexDir::Row, height: Some(row_height), gap: 4.0, padding: 4.0, corner_radius: 3.0,
        fill_color: if selected { SELECTED } else { CARD }, flex_shrink: 0.0, align_items: Some(Align::Center), ..Default::default() }, true, WidgetKind::Panel);
    let (badge, tint) = templates::badge(item.entry.template);
    ui.styled_label(row, &format!("{id}::template"), badge,
        UiStyle { width: Some(36.0), height: Some(24.0), text_color: tint, text_align: TextAlign::Center, padding: 2.0, flex_shrink: 0.0, ..Default::default() }, 11.0);
    let text = ui.panel(row, &format!("{id}::text"), UiStyle { flex_grow: 1.0, flex_shrink: 2.0, gap: 0.0, clip_children: true, ..Default::default() });
    let pinned = recent && item.entry.pinned;
    let name = ui.panel(text, &format!("{id}::title"), UiStyle { direction: FlexDir::Row, height: Some(20.0), gap: 4.0, ..Default::default() });
    if pinned {
        let pin = ui.node(Some(name), &format!("{id}::pin"), WidgetKind::Icon { glyph: lucide::PIN, size: 13.0 },
            UiStyle { width: Some(16.0), height: Some(20.0), flex_shrink: 0.0, text_color: PINK, ..Default::default() });
        ui.accessible_label(pin, "Pinned project");
    }
    ui.label_box(name, &format!("{id}::name"), &item.entry.name, UiStyle { flex_grow: 1.0, flex_shrink: 2.0, height: Some(20.0), text_color: TEXT, ..Default::default() }, 13.0);
    let (status, color) = status(ui.state, item);
    let prefix = if wide { format!("{status} · ") } else { format!("{} · {status} · ", item.entry.version) };
    let fixed_width = 8.0 + 36.0 + 77.0 + 28.0 + 12.0 + if wide { 168.0 } else { 0.0 } + if recent { 0.0 } else { 62.0 };
    let path = format!("{prefix}{}", middle_elide_path(&item.entry.root, width - fixed_width - 8.0 - text_width(&prefix, 10.5), 10.5));
    ui.label(text, &format!("{id}::path"), &path, color, 10.5, 18.0);
    if wide {
        ui.label_box(row, &format!("{id}::version"), &item.entry.version, UiStyle { width: Some(92.0), height: Some(22.0), text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, 11.0);
        ui.label_box(row, &format!("{id}::opened"), &opened(item.entry.last_opened_at), UiStyle { width: Some(68.0), height: Some(22.0), text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, 10.0);
    }
    let label = match status.as_str() {
        "Opening…" => "Opening…",
        "Maintaining…" => "Maintaining…",
        "ProjectMissing" | "ProjectUnreadable" => "Relocate…",
        "SelectEngine" => "Choose…",
        "VersionMismatch" | "EngineUnavailable" | "EngineIdentityMismatch" => if has_engine_choices(ui.state, item) { "Choose…" } else { "Installs…" },
        "StartupSceneMissing" => "Scene…",
        _ => "Open",
    };
    if !recent { ui.button(row, &format!("ProjImport_{index}"), "Import", (Some(58.0), 25.0), CARD, true); }
    ui.button(row, &format!("ProjQuick_{index}"), label, (Some(77.0), 25.0), if label == "Open" { PINK } else { CARD },
        !ui.state.active.contains(&item.entry.root) && !ui.state.cache.is_running(&item.entry.root));
    ui.icon_button(row, &format!("ProjMenu_{index}"), lucide::ELLIPSIS, None, [28.0, 25.0], false);
}

fn menu_rows(width: f32, recent: bool) -> Vec<std::ops::Range<usize>> {
    let mut rows = Vec::new();
    let (mut start, mut used) = (usize::from(!recent), 6.0);
    for (index, button_width) in MENU_WIDTHS.iter().enumerate().skip(start) {
        if index != start && used + MENU_GAP + button_width > width {
            rows.push(start..index);
            start = index;
            used = 6.0;
        }
        used += button_width + if index == start { 0.0 } else { MENU_GAP };
    }
    rows.push(start..MENU_WIDTHS.len());
    rows
}

fn row_menu(ui: &mut Ui<'_>, list: UiNodeId, item: &ProjectRow, index: usize, rows: &[std::ops::Range<usize>], gap: f32) {
    let height = rows.len() as f32 * (MENU_HEIGHT + gap) - gap;
    let slot = ui.panel(list, "HubRowMenu::slot", UiStyle { height: Some(height), flex_shrink: 0.0, align_items: Some(Align::End), gap, ..Default::default() });
    let maintenance = ui.state.cache.is_running(&item.entry.root);
    let pending = maintenance || ui.state.active.contains(&item.entry.root);
    let recent = rows[0].start == 0;
    if recent { ui.bind_pin_action(item.entry.root.clone(), !item.entry.pinned); }
    let actions = [
        ("ProjMenuPin", if item.entry.pinned { "Unpin Project" } else { "Pin Project" }, ui.state.state_error.is_none()),
        ("ProjMenuPlayer", "Run in Player", item.project.is_ok() && !pending),
        ("ProjMenuCache", "Manage Cache", item.project.is_ok() && !maintenance && !ui.state.binding_locked(&item.entry.root)),
        ("ProjMenuReveal", "Reveal in Explorer", item.entry.root.exists()),
        ("ProjMenuRemove", "Remove Record…", recent && !pending),
    ];
    for (line, cells) in rows.iter().enumerate() {
        let width = MENU_WIDTHS[cells.clone()].iter().sum::<f32>() + (cells.len() - 1) as f32 * MENU_GAP + 6.0;
        let id = if line == 0 { "HubRowMenu".into() } else { format!("HubRowMenu::{line}") };
        let menu = ui.panel(slot, &id, UiStyle { direction: FlexDir::Row, width: Some(width), height: Some(MENU_HEIGHT), flex_shrink: 0.0,
            align_items: Some(Align::Center), gap: MENU_GAP, pad: Some([3.0, 0.0, 3.0, 0.0]), fill_color: DETAIL, border_width: 1.0, border_color: EDGE, ..Default::default() });
        for cell in cells.clone() {
            let (name, label, enabled) = actions[cell];
            ui.action(menu, &format!("{name}_{index}"), UiStyle { width: Some(MENU_WIDTHS[cell]), height: Some(24.0), flex_shrink: 0.0,
                fill_color: DETAIL, text_color: if name == "ProjMenuRemove" { RED } else { TEXT }, text_align: TextAlign::Center,
                padding: 3.0, ..Default::default() }, enabled, WidgetKind::Button { label: label.into(), hovered: false, pressed: false });
        }
    }
}

fn opened(time: Option<u64>) -> String {
    let Some(time) = time else { return "—".into(); };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    match now.saturating_sub(time) / 60_000 {
        0 => "Just now".into(),
        minutes @ 1..60 => format!("{minutes}m ago"),
        minutes @ 60..1440 => format!("{}h ago", minutes / 60),
        minutes => format!("{}d ago", minutes / 1440),
    }
}

pub fn status(state: &State, row: &ProjectRow) -> (String, Color) {
    project_status(state, row, false)
}

pub fn action_status(state: &State, row: &ProjectRow) -> (String, Color) {
    project_status(state, row, true)
}

fn project_status(state: &State, row: &ProjectRow, live: bool) -> (String, Color) {
    if state.binding_locked(&row.entry.root) { return ("Updating Engine…".into(), AMBER); }
    if state.cache.is_running(&row.entry.root) { return ("Maintaining…".into(), AMBER); }
    if state.active.contains(&row.entry.root) { return ("Opening…".into(), AMBER); }
    let project = match &row.project {
        Ok(project) => project,
        Err(err) => return (err.code.clone(), if err.code.starts_with("Project") { AMBER } else { RED }),
    };
    if let Err(err) = row.scene(state, live) { return (err.code, RED); }
    let installs = state.snapshot.engines(Role::Editor);
    let mut matching = installs.iter().filter(|install| install.matches(project)).peekable();
    if let Some(first) = matching.next() {
        if matching.peek().is_some() && !row.entry.engine.as_ref().is_some_and(|root| std::iter::once(first).chain(matching).any(|install| same_directory(&install.root, root))) {
            return ("SelectEngine".into(), AMBER);
        }
        return ("Available".into(), GREEN);
    }
    if state.snapshot.installs.iter().any(|item| item.install.as_ref().is_ok_and(|install| install.matches(project)) &&
        item.roles.first().is_some_and(|check| check.as_ref().is_err_and(|err| err.code == "EngineIdentityMismatch")))
    { return ("EngineIdentityMismatch".into(), RED); }
    (if installs.is_empty() { "EngineUnavailable" } else { "VersionMismatch" }.into(), RED)
}

pub fn has_engine_choices(state: &State, row: &ProjectRow) -> bool {
    row.project.as_ref().is_ok_and(|project| state.snapshot.project_engines(project).len() > 1)
}

fn details(ui: &mut Ui<'_>, pane: UiNodeId, width: f32) {
    let Some(row) = ui.state.selected_row() else {
        ui.label(pane, "HubDetailsEmpty", "Select a project", MUTED, 13.0, 28.0);
        return;
    };
    let project = row.project.as_ref().ok();
    let (code, color) = status(ui.state, row);
    ui.label(pane, "HubSelectedName", &row.entry.name, TEXT, 17.0, 26.0);
    let actions = ui.row(pane, "HubLaunchActions", Some(30.0), CLEAR);
    let maintenance = ui.state.cache.is_running(&row.entry.root);
    let binding = ui.state.binding_locked(&row.entry.root);
    let pending = maintenance || ui.state.active.contains(&row.entry.root);
    if row.project.as_ref().is_err_and(|err| matches!(err.code.as_str(), "ProjectMissing" | "ProjectUnreadable")) {
        ui.button(actions, "HubRelocateBtn", "Relocate…", (Some(98.0), 28.0), CARD, !pending);
    } else {
        ui.button(actions, "HubOpenEditorBtn", if maintenance { "Maintaining…" } else if binding { "Updating Engine…" } else if pending { "Opening…" } else { "Open in Editor" }, (Some(107.0), 28.0), PINK, project.is_some() && !pending);
        ui.button(actions, "HubRunPlayerBtn", "Run in Player", (Some(103.0), 28.0), CARD, project.is_some() && !pending);
    }
    let content = ui.detail_content(pane, width);
    if let Some(failure) = ui.state.diagnostics.get(&row.entry.root) {
        let hint = ui.state.retry_hint(&row.entry.root);
        LaunchDiagnosticsCard::new(failure, hint.as_deref(), width - 5.0).build(ui, content);
    }
    let path = middle_elide_path(&row.entry.root, width - 13.0 - text_width("Root: ", 11.0), 11.0);
    let mut rows = vec![(format!("Root: {path}"), MUTED), (code, color)];
    if let Some(project) = project {
        rows.push((format!("Schema v{} · {}", project.manifest.schema_version, templates::detail_name(project.manifest.template)), MUTED));
        rows.push((format!("Required: {} {}", project.manifest.engine_version, project.manifest.engine_build.as_deref().unwrap_or("")), MUTED));
    }
    for (index, (text, color)) in rows.into_iter().enumerate() {
        ui.label(content, &format!("HubDetails::{index}"), &text, color, 11.0, 21.0);
    }
    if let Some(project) = project {
        engine_and_scene(ui, content, row, project, width - 5.0, binding);
        if let Some(warning) = &row.script_warning {
            ui.label(content, "HubScriptMissing", &clean_error_text(&warning.to_string()), AMBER, 11.0, 21.0);
        }
    }
    if !binding { crate::cache_view::build(ui, content, row, width - 5.0); }
    let tools = ui.row(content, "HubDetailActions", Some(28.0), CLEAR);
    ui.button(tools, "HubRevealBtn", "Reveal", (Some(65.0), 26.0), CARD, row.entry.root.exists());
    ui.button(tools, "HubRemoveRecordBtn", "Remove Record", (Some(110.0), 26.0), CARD, ui.state.snapshot.catalog.lookup(&row.entry.root).is_some() && !pending);
}

fn engine_and_scene(ui: &mut Ui<'_>, pane: UiNodeId, row: &ProjectRow, project: &Project, width: f32, binding: bool) {
    ui.label(pane, "HubDetails::engine", "Engine Installation", MUTED, 11.0, 18.0);
    let engines = ui.state.project_engine_choices(project);
    let selected = engines.iter().find(|install| row.entry.engine.as_ref().is_some_and(|root| same_directory(&install.root, root)))
        .copied().or_else(|| (engines.len() == 1).then(|| engines[0]));
    if let Some(engine) = selected {
        ui.button(pane, "HubProjEnginePickBtn", &format!("{} [{}] ▾", engine.manifest.engine_version, engine.manifest.build_id), (None, 27.0), CARD, !binding);
    } else if !engines.is_empty() {
        ui.button(pane, "HubProjEnginePickBtn", "Select Build Candidate ▾", (None, 27.0), PINK, !binding);
    } else {
        let installed = ui.state.snapshot.engines(Role::Editor).into_iter()
            .map(|install| format!("{} [{}]", install.manifest.engine_version, install.manifest.build_id)).collect::<Vec<_>>();
        if !installed.is_empty() { ui.label(pane, "HubDetails::installed_versions", &format!("Installed: {}", installed.join(", ")), MUTED, 11.0, 21.0); }
        ui.button(pane, "HubLocateMatching", "+ Locate Matching Engine…", (None, 27.0), CARD, !binding);
    }
    if ui.state.engine_menu && !binding {
        for (index, engine) in engines.iter().enumerate() {
            ui.button(pane, &format!("HubProjectEngine_{index}"), &format!("{} [{}]", engine.manifest.engine_version, engine.manifest.build_id), (None, 24.0), CARD, true);
        }
    }
    crate::binding_view::details(ui, pane, row, project, width);
    ui.label(pane, "HubDetails::scene", "Startup Scene", MUTED, 11.0, 18.0);
    let scene = row.scene(ui.state, false);
    let label = scene.as_ref().map_or_else(|_| ui.state.override_path().map_or_else(|| project.manifest.startup_scene.clone(), display_path), |scene| display_path(&scene.relative));
    ui.button(pane, "HubSceneOverridePickBtn", &format!("{label} ▾"), (None, 27.0), CARD, !binding);
    if ui.state.override_path().is_some() { ui.label(pane, "HubDetails::scene_override", "One-shot override for next launch", CYAN, 11.0, 19.0); }
    if scene.is_ok_and(|scene| scene.flat_fallback) { ui.label(pane, "HubDetails::scene_fallback", &format!("Resolved flat fallback: {label}"), CYAN, 11.0, 19.0); }
}
