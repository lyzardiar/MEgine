use crate::{shell::*, state::{ProjectRow, State}};
use me_project::{Project, ProjectTemplate, Role, same_directory};
use me_ui::{FlexDir, UiNodeId, UiStyle, WidgetKind};

pub fn build(ui: &mut Ui<'_>, parent: UiNodeId, width: f32, height: f32) {
    let narrow = width < 760.0;
    let split = ui.panel(parent, "HubProjectSplit", UiStyle { direction: if narrow { FlexDir::Column } else { FlexDir::Row }, gap: 0.0, flex_grow: 1.0, clip_children: true, ..Default::default() });
    let list = ui.panel(split, "HubProjectList", UiStyle { flex_grow: 1.0, padding: 10.0, gap: 5.0, clip_children: true, fill_color: LIST, ..Default::default() });
    toolbar(ui, list, narrow);
    let detail_height = if narrow { if ui.state.detail { 210.0 } else { 30.0 } } else { 0.0 };
    let header = (if narrow { 64.0 } else { 34.0 }) + if ui.state.add_menu { 35.0 } else { 0.0 };
    let available = height - 66.0 - header - detail_height - if narrow { 36.0 } else { 0.0 } - if ui.state.state_error.is_some() { 64.0 } else { 0.0 };
    let capacity = ((available - 56.0) / 54.0).floor().max(1.0) as usize;
    let rows = ui.state.visible_rows().enumerate().skip(ui.state.offset).take(capacity).collect::<Vec<_>>();
    if ui.state.visible_rows().next().is_none() && !ui.state.query.is_empty() {
        ui.label(list, "HubNoMatch", &format!("No projects match ‘{}’", ui.state.query), TEXT, 15.0, 30.0);
        ui.button(list, "HubClearSearch", "Clear Search", (Some(120.0), 30.0), CARD, true);
    } else if ui.state.snapshot.recent.is_empty() && ui.state.snapshot.discovered.is_empty() {
        empty(ui, list);
    } else {
        let mut group = None;
        for (index, (recent, item)) in rows {
            if group != Some(recent) {
                let (id, title) = if recent { ("HubRecent", "RECENT PROJECTS") } else { ("HubDiscovered", "DISCOVERED IN SCAN FOLDERS") };
                ui.label(list, id, title, MUTED, 11.0, 22.0);
                group = Some(recent);
            }
            project_row(ui, list, item, index, recent, width >= 1040.0);
        }
    }

    let pane = ui.panel(split, "HubProjectDetails", UiStyle { width: (!narrow).then_some(if width >= 1040.0 { 320.0 } else { 256.0 }),
        height: narrow.then_some(detail_height), padding: 8.0, gap: 4.0, flex_shrink: 0.0, clip_children: true, fill_color: DETAIL, ..Default::default() });
    if narrow { ui.button(pane, "HubDetailsToggle", if ui.state.detail { "Project Details  ▾" } else { "Project Details  ▸" }, (None, 21.0), CARD, true); }
    if !narrow || ui.state.detail { details(ui, pane); }
}

fn toolbar(ui: &mut Ui<'_>, list: UiNodeId, narrow: bool) {
    let tools = ui.row(list, "HubProjectToolbar", Some(34.0), CLEAR);
    if narrow { ui.input(tools, "HubSearchInput", &ui.state.query, "Search name or path…", FieldStyle { grow: true, invalid: false, enabled: true }); }
    let actions = if narrow { ui.row(list, "HubProjectActions", Some(30.0), CLEAR) } else { tools };
    if !narrow { ui.input(actions, "HubSearchInput", &ui.state.query, "Search name or path…", FieldStyle { grow: true, invalid: false, enabled: true }); }
    if narrow { ui.button(actions, "HubRefreshBtn", "Refresh", (Some(65.0), 27.0), CARD, true); }
    ui.button(actions, "HubAddBtn", "Add Existing ▾", (Some(104.0), 27.0), CARD, ui.state.state_error.is_none());
    ui.button(actions, "HubNewProjectBtn", "+ New Project", (Some(102.0), 27.0), PINK, ui.state.state_error.is_none());
    if ui.state.add_menu {
        let menu = ui.row(list, "HubAddMenu", Some(30.0), DETAIL);
        ui.button(menu, "HubAddFolder", "Add Project Folder…", (Some(138.0), 26.0), CARD, true);
        ui.button(menu, "HubAddManifest", "Add meproject.ron…", (Some(148.0), 26.0), CARD, true);
    }
}

fn empty(ui: &mut Ui<'_>, list: UiNodeId) {
    let available = ui.state.state_error.is_none();
    let card = ui.panel(list, "HubEmpty", UiStyle { padding: 8.0, gap: 5.0, fill_color: DETAIL, ..Default::default() });
    ui.label(card, "HubEmpty::heading", "No Recent Projects Yet", TEXT, 16.0, 26.0);
    ui.label(card, "HubEmpty::description", "Create a 2D / 3D starter project or add an existing meproject.ron folder.", MUTED, 11.0, 24.0);
    let buttons = ui.row(card, "HubEmpty::actions", Some(30.0), CLEAR);
    ui.button(buttons, "HubEmptyNewBtn", "+ New Project", (Some(105.0), 28.0), PINK, available);
    ui.button(buttons, "HubEmptyAddBtn", "Add Existing Folder…", (Some(140.0), 28.0), CARD, available);
    ui.button(card, "HubEmptyScanBtn", "Configure Scan Folders…", (Some(166.0), 28.0), CARD, available);
}

fn project_row(ui: &mut Ui<'_>, list: UiNodeId, item: &ProjectRow, index: usize, recent: bool, wide: bool) {
    let selected = ui.state.selected.as_ref() == Some(&item.entry.root);
    let id = format!("ProjRow_{index}");
    let row = ui.action(list, &id, UiStyle { direction: FlexDir::Row, height: Some(48.0), gap: 4.0, padding: 4.0, corner_radius: 3.0,
        fill_color: if selected { SELECTED } else { CARD }, flex_shrink: 0.0, align_items: Some(me_ui::Align::Center), ..Default::default() }, true, WidgetKind::Panel);
    let template = match item.entry.template {
        Some(ProjectTemplate::Canvas2D) => ("2D", CYAN),
        Some(ProjectTemplate::Basic3D) => ("3D", PURPLE),
        None => ("PRJ", MUTED),
    };
    ui.label_box(row, &format!("{id}::template"), template.0, UiStyle { width: Some(32.0), height: Some(24.0), text_color: template.1,
        flex_shrink: 0.0, ..Default::default() }, 11.0);
    let text = ui.panel(row, &format!("{id}::text"), UiStyle { flex_grow: 1.0, gap: 0.0, clip_children: true, ..Default::default() });
    ui.label(text, &format!("{id}::name"), &item.entry.name, TEXT, 13.0, 20.0);
    let (status, color) = status(ui.state, item);
    let path = if wide { format!("{} · {}", item.entry.root.display(), status) } else { format!("{} · {status} · {}", item.entry.version, item.entry.root.display()) };
    ui.label(text, &format!("{id}::path"), &path, color, 10.5, 18.0);
    if wide {
        ui.label_box(row, &format!("{id}::version"), &item.entry.version, UiStyle { width: Some(92.0), height: Some(22.0), text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, 11.0);
        ui.label_box(row, &format!("{id}::opened"), &opened(item.entry.last_opened_at), UiStyle { width: Some(68.0), height: Some(22.0), text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, 10.0);
    }
    let label = if ui.state.active.contains(&item.entry.root) { "Opening…" } else if matches!(status.as_str(), "ProjectMissing" | "ProjectUnreadable") { "Relocate…" }
        else if matches!(status.as_str(), "VersionMismatch" | "EngineUnavailable" | "EngineIdentityMismatch") { "Installs…" } else { "Open" };
    if !recent { ui.button(row, &format!("ProjImport_{index}"), "Import", (Some(58.0), 25.0), CARD, true); }
    ui.button(row, &format!("ProjQuick_{index}"), label, (Some(77.0), 25.0), if label == "Open" { PINK } else { CARD }, !ui.state.active.contains(&item.entry.root));
    if recent { ui.button(row, &format!("ProjMenu_{index}"), "⋯", (Some(23.0), 25.0), CARD, true); }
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
    if state.active.contains(&row.entry.root) { return ("Opening…".into(), AMBER); }
    let project = match &row.project {
        Ok(project) => project,
        Err(err) => return (err.code.clone(), if err.code.starts_with("Project") { AMBER } else { RED }),
    };
    if let Err(err) = project.scene(None, Role::Editor, false) { return (err.code, RED); }
    let installs = state.snapshot.engines(Role::Editor);
    if installs.iter().any(|install| install.matches(project)) { return ("Available".into(), GREEN); }
    if state.snapshot.installs.iter().any(|item| item.install.as_ref().is_ok_and(|install| install.matches(project)) &&
        item.roles.first().is_some_and(|check| check.as_ref().is_err_and(|err| err.code == "EngineIdentityMismatch")))
    { return ("EngineIdentityMismatch".into(), RED); }
    (if installs.is_empty() { "EngineUnavailable" } else { "VersionMismatch" }.into(), RED)
}

fn details(ui: &mut Ui<'_>, pane: UiNodeId) {
    let Some(row) = ui.state.selected_row() else {
        ui.label(pane, "HubDetailsEmpty", "Select a project", MUTED, 13.0, 28.0);
        return;
    };
    let project = row.project.as_ref().ok();
    let (code, color) = status(ui.state, row);
    ui.label(pane, "HubSelectedName", &row.entry.name, TEXT, 17.0, 26.0);
    let actions = ui.row(pane, "HubLaunchActions", Some(30.0), CLEAR);
    let pending = ui.state.active.contains(&row.entry.root);
    if row.project.as_ref().is_err_and(|err| matches!(err.code.as_str(), "ProjectMissing" | "ProjectUnreadable")) {
        ui.button(actions, "HubRelocateBtn", "Relocate…", (Some(98.0), 28.0), CARD, !pending);
    } else {
        ui.button(actions, "HubOpenEditorBtn", if pending { "Opening…" } else { "Open in Editor" }, (Some(107.0), 28.0), PINK, project.is_some() && !pending);
        ui.button(actions, "HubRunPlayerBtn", "Run in Player", (Some(103.0), 28.0), CARD, project.is_some() && !pending);
    }
    if let Some(failure) = ui.state.diagnostics.get(&row.entry.root) { diagnostics(ui, pane, failure); }
    let content = ui.panel(pane, "HubProjectDetailsScroll", UiStyle { clip_children: true, flex_grow: 1.0, gap: 2.0, ..Default::default() });
    let mut rows = vec![(format!("Root: {}", row.entry.root.display()), MUTED), (code, color)];
    if let Some(project) = project {
        rows.push((format!("Schema v{} · {}", project.manifest.schema_version, match project.manifest.template { Some(ProjectTemplate::Canvas2D) => "Canvas 2D", Some(ProjectTemplate::Basic3D) => "Basic 3D", None => "Existing project" }), MUTED));
        rows.push((format!("Required: {} {}", project.manifest.engine_version, project.manifest.engine_build.as_deref().unwrap_or("")), MUTED));
    }
    let offset = ui.state.detail_offset;
    let mut step = 0;
    for (text, color) in rows {
        if step >= offset { ui.label(content, &format!("HubDetails::{step}"), &text, color, 11.0, 21.0); }
        step += 1;
    }
    if let Some(project) = project {
        if step >= offset { engine_and_scene(ui, content, row, project); }
        if let Some(warning) = project.script_warning() {
            ui.label(content, "HubScriptMissing", &warning.to_string(), AMBER, 11.0, 21.0);
        }
    }
    let tools = ui.row(content, "HubDetailActions", Some(28.0), CLEAR);
    ui.button(tools, "HubRevealBtn", "Reveal", (Some(65.0), 26.0), CARD, project.is_some());
    ui.button(tools, "HubRemoveRecordBtn", "Remove Record", (Some(110.0), 26.0), CARD, ui.state.snapshot.catalog.lookup(&row.entry.root).is_some() && !pending);
}

fn engine_and_scene(ui: &mut Ui<'_>, pane: UiNodeId, row: &ProjectRow, project: &Project) {
    ui.label(pane, "HubEngineLabel", "Engine Installation", MUTED, 11.0, 18.0);
    let engines = ui.state.snapshot.project_engines(project);
    let selected = engines.iter().find(|install| row.entry.engine.as_ref().is_some_and(|root| same_directory(&install.root, root)))
        .copied().or_else(|| (engines.len() == 1).then(|| engines[0]));
    if let Some(engine) = selected {
        ui.button(pane, "HubProjEnginePickBtn", &format!("{} [{}] ▾", engine.manifest.engine_version, engine.manifest.build_id), (None, 27.0), CARD, true);
    } else if !engines.is_empty() {
        ui.button(pane, "HubProjEnginePickBtn", "Select Build Candidate ▾", (None, 27.0), PINK, true);
    } else {
        let installed = ui.state.snapshot.engines(Role::Editor).into_iter()
            .map(|install| format!("{} [{}]", install.manifest.engine_version, install.manifest.build_id)).collect::<Vec<_>>();
        if !installed.is_empty() { ui.label(pane, "HubInstalledVersions", &format!("Installed: {}", installed.join(", ")), MUTED, 11.0, 21.0); }
        ui.button(pane, "HubLocateMatching", "+ Locate Matching Engine…", (None, 27.0), CARD, true);
    }
    if ui.state.engine_menu {
        for (index, engine) in engines.iter().enumerate() {
            ui.button(pane, &format!("HubProjectEngine_{index}"), &format!("{} [{}]", engine.manifest.engine_version, engine.manifest.build_id), (None, 24.0), CARD, true);
        }
    }
    ui.label(pane, "HubSceneLabel", "Startup Scene", MUTED, 11.0, 18.0);
    let scene = project.scene(ui.state.override_path(), Role::Editor, false);
    let label = scene.as_ref().map_or_else(|_| ui.state.override_path().map_or_else(|| project.manifest.startup_scene.clone(), |path| path.display().to_string()), |scene| scene.relative.display().to_string());
    ui.button(pane, "HubSceneOverridePickBtn", &format!("{label} ▾"), (None, 27.0), CARD, true);
    if ui.state.override_path().is_some() { ui.label(pane, "HubSceneOverride", "One-shot override for next launch", CYAN, 11.0, 19.0); }
    if scene.is_ok_and(|scene| scene.flat_fallback) { ui.label(pane, "HubSceneFallback", &format!("Resolved flat fallback: {label}"), CYAN, 11.0, 19.0); }
}

fn diagnostics(ui: &mut Ui<'_>, pane: UiNodeId, failure: &crate::launch_runner::Failure) {
    let card = ui.panel(pane, "LaunchDiagnosticsCard", UiStyle { padding: 4.0, gap: 2.0, fill_color: CARD, flex_shrink: 0.0, ..Default::default() });
    let timeout = failure.error.code == "StartupTimeout";
    ui.label(card, "LaunchDiagnosticsCard::code", &failure.error.code, if timeout { AMBER } else { RED }, 12.0, 19.0);
    ui.label(card, "LaunchDiagnosticsCard::message", &failure.error.message, TEXT, 10.0, 18.0);
    let actions = ui.row(card, "LaunchDiagnosticsCard::actions", Some(26.0), CLEAR);
    if timeout {
        ui.button(actions, "HubKeepWaiting", "Keep Waiting", (Some(90.0), 24.0), CARD, true);
        ui.button(actions, "HubCancelLaunch", "Cancel & Unlock", (Some(112.0), 24.0), CARD, true);
    } else {
        ui.button(actions, "HubRetryLaunch", "Retry Launch", (Some(89.0), 24.0), CARD, true);
        if failure.attempt_dir.is_some() { ui.button(actions, "HubOpenLogs", "Open Logs", (Some(76.0), 24.0), CARD, true); }
        if failure.error.code == "UnsupportedSceneForTarget" {
            ui.button(actions, "HubOpenInEditorInstead", "Open in Editor", (Some(100.0), 24.0), CARD, true);
            ui.button(card, "HubPickCompatibleScene", "Choose Compatible Scene…", (None, 24.0), CARD, true);
        }
    }
}
