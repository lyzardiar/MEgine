use super::*;

#[cfg(test)]
mod native_hint_tests;
#[cfg(test)]
mod capture_tests;

const WRAPPED_ERROR_STEP: f32 = 18.0;

pub(super) fn attach(ui: &mut Ui<'_>, root: UiNodeId, width: f32, height: f32) {
    let state = ui.state;
    let Some(dialog) = state.external_projects.dialog.as_ref() else { return; };
    let native_hint = if matches!(dialog, Dialog::Folder(Folder::Native)) { ui.ui().native_folder_hint() } else { None };
    let width_modal = match dialog {
        Dialog::ProbeReport => 780.0_f32,
        Dialog::CreatorColor(_) => 520.0,
        _ => 622.0,
    }.min((width - 32.0).max(0.0));
    let native_error_lines = if matches!(dialog, Dialog::Folder(Folder::Native)) {
        native_error_lines(ui.ui().error.as_deref(), width_modal)
    } else { Vec::new() };
    let extra_error_h = native_error_lines.len().saturating_sub(1) as f32 * WRAPPED_ERROR_STEP;
    let height_modal = match dialog {
        Dialog::Pending if ui.ui().opening_creator() => 230.0,
        Dialog::Settings if matches!(ui.ui().preferences.tab, preferences::Tab::Copilot | preferences::Tab::Shortcuts) => 432.0,
        Dialog::Folder(Folder::Native) if native_hint.is_some() => 244.0 + extra_error_h,
        Dialog::Folder(Folder::Native) => 184.0 + extra_error_h,
        Dialog::Settings => 328.0, Dialog::Disable { .. } => 142.0, Dialog::Folder(_) => 184.0, Dialog::Pending => 174.0,
        Dialog::Rejected => 270.0, Dialog::Choice { matches, .. } => 154.0 + matches.len().min(8) as f32 * ROW,
        Dialog::ProbeReport => 560.0,
        Dialog::CreatorScenes { .. } => 306.0,
        Dialog::CreatorColor(_) => 352.0,
        Dialog::CreatorLink(Ok(plan)) if plan.entry != plan.document => 287.0,
        Dialog::CreatorLink(_) => 263.0,
    }.min((height - 32.0).max(0.0));
    let overlay = ui.node(root, "ExternalOverlay", WidgetKind::Panel, [0.0, 0.0, width, height], UiStyle {
        popup: true, fill_color: [0.12, 0.09, 0.13, 0.42], corner_radius: 0.0, ..Default::default()
    });
    let panel = ui.panel(overlay, "ExternalDialog", [(width - width_modal) * 0.5, (height - height_modal) * 0.5, width_modal, height_modal], pk::SIDE, true);
    let width = width_modal;
    let h = height_modal;
    match dialog {
        Dialog::Settings => settings(ui, panel, width, h),
        Dialog::Disable { id } => {
            let title = ui.ui().registry.list().into_iter().find(|(adapter, _)| adapter.id == *id).map_or("adapter", |(adapter, _)| adapter.name);
            heading(ui, panel, width, "Disable External Project Adapter");
            ui.label(panel, "ExternalDisablePrompt", format!("Disable {title} and close its previews?"), [13.0, 47.0, width - 26.0, ROW], pk::TEXT, 13.0);
            footer(ui, panel, width, h, &[("ExternalDisableConfirm", "Disable & Close", 136.0), ("ExternalCancel", "Cancel", 80.0)]);
        }
        Dialog::Folder(kind) => folder(ui, panel, width, h, *kind, native_hint.as_deref(), &native_error_lines),
        Dialog::Pending if ui.ui().opening_creator() => linked_opening(ui, panel, width, h),
        Dialog::Pending => {
            heading(ui, panel, width, "Open External Project");
            let loading = ui.ui().registry.loading().map(|probe| {
                let version = version_text(probe.version.as_ref());
                let name = probe.declaration.map_or("External project", |adapter| adapter.name);
                format!("{} · {name} {version} · Read-only", probe.name)
            });
            let path = ui.ui().pending.as_deref().map_or_else(String::new, me_project::cache_paths::display);
            let progress = ui.ui().registry.scan_status();
            let message = progress.as_deref().unwrap_or(if loading.is_some() { "Opening read-only preview…" } else { "Checking project…" });
            ui.label(panel, "ExternalProgress", message, [13.0, 43.0, width - 26.0, ROW], pk::HI, 13.0);
            ui.copy_path(panel, "ExternalPendingPath", "Folder", &path, [6.0, 67.0, width - 12.0, ROW], false);
            if let Some(loading) = loading { ui.label(panel, "ExternalDetectedProject", loading, [13.0, 94.0, width - 26.0, ROW], pk::INFO, 12.0); }
            footer(ui, panel, width, h, &[(PREFERENCES, "Preferences…", 112.0), ("ExternalCancel", "Cancel", 80.0)]);
        }
        Dialog::Rejected => rejected(ui, panel, width, h),
        Dialog::Choice { root, matches, selected } => {
            let root = me_project::cache_paths::display(root);
            let selected = *selected;
            let choices: Vec<_> = matches.iter().enumerate().take(8).map(|(i, (adapter, probe))| (i, format!("{} · Detected {}", adapter.name, version_text(probe.version.as_ref())))).collect();
            heading(ui, panel, width, "Choose an External Project Adapter");
            ui.copy_path(panel, "ExternalChoicePath", "Folder", &root, [6.0, 43.0, width - 12.0, ROW], false);
            for (i, title) in choices { ui.row(panel, &format!("ExternalChoice_{i}"), title, [6.0, 74.0 + i as f32 * ROW, width - 12.0, ROW], selected == Some(i), pk::TEXT); }
            if selected.is_some() { footer(ui, panel, width, h, &[("ExternalContinue", "Continue", 95.0), ("ExternalCancel", "Cancel", 80.0)]); }
            else { footer(ui, panel, width, h, &[("ExternalCancel", "Cancel", 80.0)]); }
        }
        Dialog::ProbeReport => {
            heading(ui, panel, width, "Compatibility Report");
            let path = ui.ui().blocked.as_ref().map_or_else(String::new, |(path, _)| me_project::cache_paths::display(path));
            ui.copy_path(panel, "ExternalProbePath", "Folder", &path, [6.0, 38.0, width - 12.0, ROW], false);
            report(ui, panel, [5.0, 66.0, width - 10.0, h - 111.0], true);
            footer(ui, panel, width, h, &[("ExternalCancel", "Back", 80.0)]);
        }
        Dialog::CreatorScenes { page } => creator_scenes(ui, panel, width, h, *page),
        Dialog::CreatorColor(picker) => {
            heading(ui, panel, width, "Choose color");
            super::color::attach(ui, panel, width, h, picker);
            footer(ui, panel, width, h, &[("ExternalColorConfirm", "Use color", 94.), ("ExternalCancel", "Cancel", 80.)]);
        }
        Dialog::CreatorLink(plan) => creator_link(ui, panel, width, h, plan),
    }
}

fn creator_scenes(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32, page: usize) {
    use read_only_link::PAGE_SIZE;
    heading(ui, panel, width, "Choose the game's start scene");
    let project = &ui.state.external_projects;
    let document = project.scene().map_or("", |doc| doc.path.as_str());
    ui.copy_path(panel, "ExternalLinkDocument", "Keep editing", document, [6., 38., width - 12., ROW], false);
    ui.label(panel, "ExternalEntryHint", "Play starts this scene. You can review or cancel before opening Creator.",
        [13., 63., width - 26., ROW], pk::TEXT, 12.);
    let pages = project.start_scenes().count().div_ceil(PAGE_SIZE);
    let row_height = ((height - 139.) / PAGE_SIZE as f32).clamp(16., 27.);
    for (row, (i, path)) in project.start_scenes().skip(page * PAGE_SIZE).take(PAGE_SIZE).enumerate() {
        ui.row(panel, &format!("ExternalCreatorEntry_{i}"), path,
            [8., 90. + row as f32 * row_height, width - 16., row_height - 1.], false, pk::HI);
    }
    if pages > 1 {
        let y = height - 40.;
        if page > 0 {
            ui.button(panel, "ExternalCreatorPrev", "Previous", [12., y, 78., 28.], false);
        }
        ui.label(panel, "ExternalLinkPage", format!("{} / {pages}", page + 1), [96., y, 70., 28.], pk::MUTED, 12.);
        if page + 1 < pages {
            ui.button(panel, "ExternalCreatorNext", "Next", [167., y, 66., 28.], false);
        }
    }
    footer(ui, panel, width, height, &[("ExternalCancel", "Cancel", 80.)]);
}

fn creator_link(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32, plan: &Result<read_only_link::Plan, String>) {
    heading(ui, panel, width, "Link & Edit in Creator");
    match plan {
        Ok(plan) => {
            ui.copy_path(panel, "ExternalLinkProject", "Project", &me_project::cache_paths::display(&plan.root), [6.0, 40.0, width - 12.0, ROW], false);
            ui.copy_path(panel, "ExternalLinkEngine", "Creator", &me_project::cache_paths::display(&plan.engine), [6.0, 64.0, width - 12.0, ROW], false);
            ui.copy_path(panel, "ExternalLinkEntry", "Start scene", &plan.entry, [6.0, 88.0, width - 12.0, ROW], false);
            let dy = if plan.entry != plan.document {
                ui.copy_path(panel, "ExternalLinkDocument", "Edit", &plan.document, [6., 112., width - 12., ROW], false);
                24.
            } else { 0. };
            ui.label(panel, "ExternalLinkWarning1", "Creator will open this project and may run its scripts and extensions.", [13.0, 123.0 + dy, width - 26.0, ROW], pk::WARN, 13.0);
            ui.label(panel, "ExternalLinkWarning2", "Creator may create import metadata. Only continue if you trust this project.", [13.0, 147.0 + dy, width - 26.0, ROW], pk::WARN, 13.0);
            error(ui, panel, width, 176.0 + dy);
            footer(ui, panel, width, height, &[("ExternalCreatorLinkConfirm", "Trust & Link", 117.0), ("ExternalCancel", "Cancel", 80.0)]);
        }
        Err(reason) => {
            ui.copy(panel, "ExternalLinkReason", "", reason, [6.0, 43.0, width - 12.0, ROW], false);
            ui.label(panel, "ExternalLinkGuide1", "This preview is read-only. To start Creator Link you can use the trusted", [13.0, 82.0, width - 26.0, ROW], pk::TEXT, 13.0);
            ui.label(panel, "ExternalLinkGuide2", "MEngine launcher from its repository, choosing your own .scene file:", [13.0, 106.0, width - 26.0, ROW], pk::TEXT, 13.0);
            ui.copy(panel, "ExternalLinkCommand", "", "start-creator.bat \"<project>\" \"<Creator 3.8.5 installation>\" \"assets/start.scene\"", [6.0, 137.0, width - 12.0, ROW], false);
            ui.label(panel, "ExternalLinkGuide3", "Only run it for projects you trust. It installs the extension and opens the project.", [13.0, 171.0, width - 26.0, ROW], pk::WARN, 12.0);
            footer(ui, panel, width, height, &[("ExternalCancel", "Close", 80.0)]);
        }
    }
}

fn linked_opening(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, h: f32) {
    let Some(link) = ui.ui().link.as_ref() else { return; };
    let entry = link.entry.clone();
    let document = link.startup_document().unwrap_or(&entry).to_owned();
    let queued = link.play_queued();
    let show_play = link.startup_play_available();
    let progress = ui.ui().registry.scan_status().unwrap_or_else(|| link.status.clone());
    let path = ui.ui().pending.as_deref().map_or_else(String::new, me_project::cache_paths::display);

    heading(ui, panel, width, "Open in Creator Link");
    ui.label(panel, "ExternalProgress", progress, [13., 43., width - 26., ROW], pk::HI, 13.);
    ui.copy_path(panel, "ExternalPendingPath", "Project", &path, [6., 70., width - 12., ROW], false);
    ui.copy_path(panel, "ExternalPendingEdit", "Edit", &document, [6., 95., width - 12., ROW], false);
    ui.copy_path(panel, "ExternalPendingEntry", "Start scene", &entry, [6., 120., width - 12., ROW], false);
    if show_play {
        let hint = if queued { "Play queued · the game will start after import." }
            else { "Ctrl+P to start the game when the project is ready." };
        ui.label(panel, "ExternalPendingStatus", hint, [13., 151., width - 26., ROW], pk::INFO, 12.);
    }

    let mut actions = Vec::with_capacity(4);
    if width >= 504. || !show_play { actions.push((PREFERENCES, "Preferences…", 112.)); }
    // The queue button must not turn into a Cancel button under a double-click.
    if queued { actions.push(("LinkCancelQueuedPlay", "Cancel Play", 94.)); }
    if show_play {
        let label = if queued { "Play queued" } else { "Play when ready" };
        actions.push(("LinkQueuePlay", label, 135.));
    }
    actions.push(("ExternalCancel", "Cancel open", 106.));
    footer(ui, panel, width, h, &actions);
}

fn heading(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, title: &str) {
    ui.panel(panel, "ExternalDialogTitleBar", [0.0, 0.0, width, 34.0], pk::TITLE, false);
    ui.label(panel, "ExternalDialogTitle", title, [13.0, 6.0, width - 26.0, ROW], pk::HI, 14.0);
}

fn footer(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32, buttons: &[(&str, &str, f32)]) {
    let mut x = width - 12.0 - buttons.iter().map(|button| button.2 + 6.0).sum::<f32>();
    for &(id, title, w) in buttons {
        ui.button(panel, id, title, [x + 6.0, height - 40.0, w, 28.0], false);
        x += w + 6.0;
    }
}

fn error(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, y: f32) {
    if let Some(message) = ui.ui().error.clone() {
        ui.copy(panel, "ExternalDialogError", "", &message, [6.0, y, width - 12.0, ROW], false);
    }
}

fn settings(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32) {
    use preferences::{Shortcut, Tab};
    heading(ui, panel, width, "Preferences");
    if width >= 300.0 { ui.label(panel, "ExternalUserScope", "User settings \u{00b7} All projects", [width - 197.0, 6.0, 184.0, ROW], pk::TEXT, 12.0); }
    let tab = ui.ui().preferences.tab;
    let button_w = ((width - 44.0) * 0.25).min(124.0);
    for (index, (target, id, label)) in Tab::ALL.into_iter().enumerate() {
        ui.button(panel, id, label, [13.0 + index as f32 * (button_w + 6.0), 40.0, button_w, 26.0], tab == target);
    }
    match tab {
        Tab::Projects => project_settings(ui, panel, width),
        Tab::General => {
            let slate = ui.ui().preferences.slate();
            let interval = ui.ui().preferences.autosave_label();
            setting_button(ui, panel, width, 82.0, "PrefTheme", "Editor theme", if slate { "Slate" } else { "Dark" });
            setting_button(ui, panel, width, 118.0, "PrefAutosave", "Scene recovery autosave interval", interval);
            ui.label(panel, "PrefAutoHelp", "Autosave writes a recovery snapshot while a scene has unsaved changes.", [13.0, 156.0, width - 26.0, ROW], pk::TEXT, 12.0);
        }
        Tab::Shortcuts => {
            let page = ui.ui().preferences.shortcut_page;
            let size = preferences::SHORTCUT_PAGE_SIZE;
            let pages = Shortcut::ALL.len().div_ceil(size);
            for (i, entry) in Shortcut::ALL.iter().skip(page * size).take(size).enumerate() {
                let prefs = &ui.ui().preferences;
                let chord = if prefs.capture == Some(entry.action) { "Press keys…".into() } else { prefs.shortcut_label(entry.action) };
                setting_button(ui, panel, width, 82.0 + i as f32 * 34.0, entry.setting, entry.label, chord);
            }
            if page > 0 { ui.button(panel, "PrefShortcutPrev", "Previous", [13.0, 293.0, 84.0, 26.0], false); }
            if page + 1 < pages { ui.button(panel, "PrefShortcutNext", "Next", [103.0, 293.0, 74.0, 26.0], false); }
            ui.label(panel, "PrefShortcutPage", &format!("{} / {pages}", page + 1), [187.0, 293.0, 86.0, ROW], pk::TEXT, 12.0);
            ui.label(panel, "PrefShortcutHelp", "Ctrl+Shift[+Alt] + letter. Backspace restores the default.", [13.0, 324.0, width - 26.0, ROW], pk::TEXT, 12.0);
        }
        Tab::Copilot => copilot_settings(ui, panel, width),
    }
    error(ui, panel, width, height - 75.0);
    let close = ("ExternalCancel", "Close", 80.0);
    match tab {
        Tab::Projects if ui.ui().retry_setting.is_some() => footer(ui, panel, width, height, &[("ExternalSettingsRetry", "Retry", 80.0), close]),
        Tab::Copilot if ui.ui().preferences.profile_position().3 && !ui.state.copilot_profiles_locked() => {
            footer(ui, panel, width, height, &[("PrefCopilotReset", "Use environment", 112.0), close]);
        }
        _ => footer(ui, panel, width, height, &[close]),
    }
}

fn project_settings(ui: &mut Ui<'_>, panel: UiNodeId, width: f32) {
    ui.label(panel, "ExternalBrowserHeading", "Project Browser", [13.0, 77.0, width - 26.0, ROW], pk::HI, 13.0);
    let enabled = ui.ui().thumbnail_prefetch();
    ui.label(panel, "ExternalPrefetchLabel", "Prefetch thumbnails beyond the visible rows", [13.0, 105.0, width - 130.0, ROW], pk::TEXT, 13.0);
    ui.button(panel, PREFETCH, if enabled { "On" } else { "Off" }, [width - 101.0, 103.0, 88.0, 28.0], enabled);
    ui.label(panel, "ExternalAdaptersHeading", "External Project Adapters", [13.0, 141.0, width - 26.0, ROW], pk::HI, 13.0);
    for (i, (adapter, enabled)) in ui.ui().registry.list().into_iter().enumerate() {
        let y = 167.0 + i as f32 * 36.0;
        ui.label(panel, &format!("ExternalAdapterName_{i}"), format!("{}   {}   Read-only preview", adapter.name, adapter.versions.join(", ")),
            [13.0, y + 2.0, width - 130.0, ROW], pk::TEXT, 13.0);
        ui.button(panel, &format!("ExternalAdapter_{i}"), if enabled { "On" } else { "Off" }, [width - 101.0, y, 88.0, 28.0], enabled);
    }
}

fn setting_button(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, y: f32, id: &str, label: &str, value: impl Into<String>) {
    ui.label(panel, &format!("{id}Label"), label, [13.0, y + 2.0, width - 158.0, ROW], pk::TEXT, 13.0);
    ui.button(panel, id, value, [width - 137.0, y, 124.0, 28.0], false);
}

fn copilot_settings(ui: &mut Ui<'_>, panel: UiNodeId, width: f32) {
    let prefs = &ui.ui().preferences;
    let (index, count, active, has_default) = prefs.profile_position();
    let confirm_delete = prefs.confirming_profile_delete();
    let locked = ui.state.copilot_profiles_locked();
    let (probe_status, testing) = prefs.copilot_probe_status();
    let endpoint = prefs.endpoint.clone();
    let model = prefs.model.clone();
    let masked = "•".repeat(prefs.key_draft.chars().count().min(28));
    let has_key = prefs.has_api_key();
    let key_status = if has_key { "Session key set" } else { "Enter a session key (optional)" };
    let profile_status = match index {
        Some(index) => format!("Profile {} of {count}{}", index + 1, if active { " · Default" } else if !has_default { " · Environment default" } else { "" }),
        None if !has_default && count == 0 => "Default: Environment settings".into(),
        None if !has_default => "New profile · Environment default".into(),
        None => "New profile".into(),
    };
    ui.label(panel, "PrefCopilotProfileState", profile_status, [13.0, 74.0, width - 26.0, ROW], pk::HI, 13.0);
    if index.is_some_and(|index| index > 0) || (index.is_none() && count > 1) {
        ui.button(panel, "PrefCopilotPrevious", "Previous", [13.0, 101.0, 69.0, 28.0], false);
    }
    if index.map_or(count > 0, |index| index + 1 < count) {
        ui.button(panel, "PrefCopilotNext", "Next", [88.0, 101.0, 56.0, 28.0], false);
    }
    ui.button(panel, "PrefCopilotNew", "New profile", [width - 101.0, 101.0, 88.0, 28.0], false);
    let field_x = if width < 360.0 { 93.0 } else { 118.0 };
    for (i, (id, label, value, placeholder)) in [
        ("PrefEndpoint", "API endpoint", endpoint, "https://provider.example/v1"),
        ("PrefModel", "Model", model, "Model ID"),
        ("PrefApiKey", "API key", masked, key_status),
    ].into_iter().enumerate() {
        let y = 137.0 + i as f32 * 34.0;
        ui.label(panel, &format!("{id}Label"), label, [13.0, y + 2.0, field_x - 17.0, ROW], pk::TEXT, 13.0);
        let focused = ui.ui().focus == id;
        let ime_preedit = if focused && id != "PrefApiKey" { ui.ui().ime_preedit.clone() } else { String::new() };
        ui.ui().focus_order.borrow_mut().push(id.into());
        let input = ui.node(panel, id, WidgetKind::TextInput { value, placeholder: placeholder.into(), focused, ime_preedit },
            [field_x, y, width - field_x - 13.0, 28.0], UiStyle { fill_color: pk::INPUT, text_color: pk::TEXT, border_width: 1.0,
                border_color: if focused { pk::SEL_BORDER } else { pk::LINE }, corner_radius: 3.0, padding: 7.0, ..Default::default() });
        if let Some(node) = ui.tree.get_mut(input) { node.accessible_label = Some(label.into()); }
    }
    if confirm_delete {
        ui.label(panel, "PrefCopilotDeletePrompt", "Delete this profile?", [13.0, 243.0, width - 149.0, ROW], pk::WARN, 12.0);
        ui.button(panel, "PrefCopilotKeep", "Keep", [width - 130.0, 241.0, 52.0, 28.0], false);
        ui.button(panel, "PrefCopilotConfirmDelete", "Delete", [width - 72.0, 241.0, 59.0, 28.0], false);
    } else {
        if locked && active {
            ui.label(panel, "PrefCopilotLocked", "Finish the request or review pending changes.", [13.0, 243.0, width - 26.0, ROW], pk::TEXT, 12.0);
        } else {
            ui.button(panel, "PrefCopilotSave", if locked { "Save" } else { "Apply & Use" }, [13.0, 241.0, 85.0, 28.0], true);
        }
        if index.is_some() && !active && !locked { ui.button(panel, "PrefCopilotUse", "Use saved", [104.0, 241.0, 70.0, 28.0], false); }
        if index.is_some() && (!locked || (!active && count > 1)) { ui.button(panel, "PrefCopilotDelete", "Delete…", [width - 70.0, 241.0, 57.0, 28.0], false); }
    }
    if has_key && !confirm_delete { ui.button(panel, "PrefClearKey", "Clear key", [width - 77.0, 276.0, 64.0, 28.0], false); }
    if testing { ui.button(panel, "PrefCopilotCancelTest", "Cancel test", [13.0, 276.0, 114.0, 28.0], false); }
    else { ui.button(panel, "PrefCopilotTest", "Send test request", [13.0, 276.0, 114.0, 28.0], false); }
    ui.label(panel, "PrefCopilotTestHelp", "Sends a short chat request to this endpoint.", [13.0, 305.0, width - 26.0, ROW], pk::TEXT, 12.0);
    if !probe_status.is_empty() {
        ui.label(panel, "PrefCopilotTestStatus", probe_status, [13.0, 329.0, width - 26.0, ROW], pk::HI, 12.0);
    } else {
        ui.label(panel, "PrefCopilotKeyHelp", "Compatible API · Session-only keys", [13.0, 329.0, width - 26.0, ROW], pk::TEXT, 12.0);
    }
}

fn native_error_lines(error: Option<&str>, width: f32) -> Vec<String> {
    let Some(message) = error else { return Vec::new(); };
    let reason = message.split_once(" · ").map_or(message, |(reason, _)| reason);
    let max_width = (width - 58.0).max(40.0);
    if crate::kit::measure(reason, 12.0, FontKind::Sans) <= max_width { return vec![reason.into()]; }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in reason.split_whitespace() {
        let candidate = if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
        if !current.is_empty() && crate::kit::measure(&candidate, 12.0, FontKind::Sans) > max_width {
            lines.push(std::mem::replace(&mut current, word.to_owned()));
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() { lines.push(current); }
    lines
}

fn folder(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32, kind: Folder, native_hint: Option<&str>, native_error_lines: &[String]) {
    let native_prompt;
    let (title, prompt, action) = match kind {
        Folder::External => ("Select External Project Folder", "Select the folder that contains package.json and assets/.", "Select Folder"),
        Folder::Native => {
            native_prompt = format!("Select the folder that contains {}.", me_project::PROJECT_FILE);
            ("Select MEgine Project Folder", native_prompt.as_str(), "Open Project")
        }
        Folder::Export => ("Export Compatibility Report", "Enter an absolute JSON path outside the external project.", "Export JSON"),
    };
    heading(ui, panel, width, title);
    let compact = native_hint.is_some() && height < 203.0;
    let (prompt_y, prompt_height, field_y) = if compact { (37.0, 20.0, 60.0) } else { (43.0, ROW, 76.0) };
    ui.label(panel, "ExternalFolderPrompt", prompt, [13.0, prompt_y, width - 26.0, prompt_height], pk::TEXT, 13.0);
    let focused = ui.ui().focus == "ExternalPath";
    let value = ui.ui().path.clone();
    let ime_preedit = ui.ui().ime_preedit.clone();
    ui.ui().focus_order.borrow_mut().push("ExternalPath".into());
    ui.node(panel, "ExternalPath", WidgetKind::TextInput { value, placeholder: "Absolute path".into(), focused, ime_preedit },
        [12.0, field_y, width - 124.0, 30.0], UiStyle { fill_color: pk::INPUT, text_color: pk::TEXT,
            border_width: 1.0, border_color: if focused { pk::SEL_BORDER } else { pk::LINE }, corner_radius: 3.0, padding: 8.0, ..Default::default() });
    ui.button(panel, "ExternalBrowse", "Browse…", [width - 102.0, field_y + 1.0, 89.0, 28.0], false);
    let error_y = field_y + 35.0;
    if kind == Folder::Native {
        let extra_error_h = native_error_lines.len().saturating_sub(1) as f32 * WRAPPED_ERROR_STEP;
        if let Some(message) = ui.ui().error.clone() {
            let first = native_error_lines.first().map_or(message.as_str(), String::as_str);
            ui.copy_as(panel, "ExternalDialogError", first, &message, [6.0, error_y, width - 12.0, ROW], false);
            for (index, line) in native_error_lines.iter().enumerate().skip(1) {
                ui.label(panel, &format!("ExternalDialogErrorLine_{index}"), line,
                    [14.0, error_y + 22.0 + (index - 1) as f32 * WRAPPED_ERROR_STEP, width - 26.0, WRAPPED_ERROR_STEP], pk::TEXT, 12.0);
            }
        }
        if let Some(path) = native_hint {
            let hint_y = error_y + 26.0 + extra_error_h;
            let stacked = height >= 240.0;
            let (hint_width, fill_x, fill_y) = if stacked { (width - 12.0, 13.0, hint_y + 28.0) } else { (width - 103.0, width - 90.0, hint_y) };
            let title = if stacked || width >= 392.0 { "Nearby project" } else { "" };
            ui.copy_path(panel, "ExternalNativeFolderHint", title, path, [6.0, hint_y, hint_width, ROW], false);
            let fill = ui.button(panel, "ExternalUseNativeFolderHint", "Fill path", [fill_x, fill_y, 77.0, ROW], false);
            if let Some(node) = ui.tree.get_mut(fill) { node.accessible_label = Some("Fill suggested project path".into()); }
        }
    } else {
        error(ui, panel, width, error_y);
    }
    footer(ui, panel, width, height, &[("ExternalSubmit", action, 116.0), ("ExternalCancel", "Cancel", 80.0)]);
}

fn rejected(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32) {
    let Some((root, probe)) = ui.ui().blocked.as_ref() else { return; };
    let path = me_project::cache_paths::display(root);
    let code = probe.issues.first().map_or(probe.status, |issue| issue.code);
    let status = match code {
        "NOT_RECOGNIZED" => "Project format not recognized",
        "VERSION_UNKNOWN" => "Creator version could not be determined",
        "VERSION_UNSUPPORTED" => "Creator version is unsupported",
        "SOURCE_CHANGED" => "Project files changed while opening",
        _ => "Could not open project",
    };
    let version = version_text(probe.version.as_ref());
    let version_field = "package.json → creator.version";
    let versions = probe.declaration.map_or_else(String::new, |declaration| declaration.versions.join(", "));
    let detail = probe.issues.first().map(describe_issue);
    heading(ui, panel, width, "Open External Project");
    ui.label(panel, "ExternalRejectedTitle", status, [13.0, 42.0, width - 26.0, ROW], pk::ERR, 14.0);
    ui.copy_path(panel, "ExternalRejectedPath", "Folder", &path, [6.0, 68.0, width - 12.0, ROW], false);
    ui.copy(panel, "ExternalRejectedCode", "Code", code, [6.0, 95.0, width - 12.0, ROW], false);
    if matches!(code, "VERSION_UNKNOWN" | "VERSION_UNSUPPORTED") {
        ui.copy(panel, "ExternalRejectedVersion", version_field, &version, [6.0, 122.0, width - 12.0, ROW], false);
        ui.copy(panel, "ExternalSupportedVersions", "Supported", &versions, [6.0, 149.0, width - 12.0, ROW], false);
    } else if let Some(detail) = detail {
        ui.copy(panel, "ExternalRejectedReason", "Reason", &detail, [6.0, 122.0, width - 12.0, ROW], false);
    }
    let mut buttons = vec![("ExternalProbeReport", "Report", 80.0)];
    if matches!(code, "SOURCE_CHANGED" | "IO_ERROR") { buttons.push(("ExternalRetry", "Retry", 80.0)); }
    buttons.extend([("ExternalChooseAgain", "Choose Folder…", 122.0), ("ExternalCancel", "Close", 80.0)]);
    footer(ui, panel, width, height, &buttons);
}
