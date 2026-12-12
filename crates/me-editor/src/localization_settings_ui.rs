//! Project locale configuration and its own bounded undo/redo history.

use crate::{kit, localization_actions as actions, localization_ui as ui, state::{ActiveModal, EditorState, SettingsCategory}, theme_ext::pk};
use me_app::App;
use me_project::localization_settings::{PROJECT_LOCALIZATION_REL_PATH as CONFIG, USER_LOCALE_REL_PATH, ProjectLocalizationSettings as Settings, StartupLocalePolicy, normalize_locale_tag};
use me_ui::{UiNodeId, UiTree};
use std::{collections::BTreeSet, fs, io::ErrorKind, path::{Path, PathBuf}};

#[derive(Clone, PartialEq, Eq)]
enum Disk { Legacy, Saved(Settings), Quarantined(String) }

impl Disk {
    fn read(root: &Path) -> Self {
        match fs::read_to_string(root.join(CONFIG)) {
            Ok(text) => Settings::from_ron(&text).map_or_else(Self::Quarantined, Self::Saved),
            Err(error) if error.kind() == ErrorKind::NotFound => Self::Legacy,
            Err(error) => Self::Quarantined(error.to_string()),
        }
    }
    fn value(&self) -> Settings { if let Self::Saved(settings) = self { settings.clone() } else { Settings::default() } }
    fn write(&self, root: &Path) -> Result<(), String> {
        match self {
            Self::Legacy => remove(&root.join(CONFIG)),
            Self::Saved(settings) => settings.save(root),
            Self::Quarantined(_) => Err("Reload the quarantined localization file from disk".into()),
        }
    }
}

#[derive(Default)]
pub(crate) struct Inspector {
    root: PathBuf,
    undo: Vec<Disk>,
    redo: Vec<Disk>,
    section: usize,
    locale: usize,
    table: usize,
    error: Option<String>,
    cycle: Vec<String>,
}

fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn active(state: &EditorState) -> bool { state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Localization }

pub(crate) fn open(state: &mut EditorState) {
    state.close_menus();
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Localization;
    let inspector = state.localization_authoring.settings.get_mut();
    if inspector.root != state.project_root { *inspector = Inspector { root: state.project_root.clone(), ..Default::default() }; }
}

fn commit(state: &mut EditorState, app: &mut App, update: impl FnOnce(&mut Settings), force: bool) {
    if state.is_playing { return; }
    let before = Disk::read(&state.project_root);
    if matches!(before, Disk::Quarantined(_)) && !force { return; }
    let mut value = before.value();
    update(&mut value);
    let inspector = state.localization_authoring.settings.get_mut();
    inspector.cycle.clear();
    let result = value.normalized().and_then(|value| {
        let after = Disk::Saved(value);
        if before == after { return Ok(false); }
        after.write(&state.project_root)?;
        if !matches!(before, Disk::Quarantined(_)) {
            inspector.undo.push(before);
            if inspector.undo.len() > 64 { inspector.undo.remove(0); }
        } else { inspector.undo.clear(); }
        inspector.redo.clear();
        Ok(true)
    });
    if matches!(result, Ok(true)) { actions::reload_authored_catalog(app); }
    inspector.error = result.err();
}

fn history(state: &mut EditorState, app: &mut App, redo: bool) {
    if state.is_playing { return; }
    let inspector = state.localization_authoring.settings.get_mut();
    let (from, to) = if redo { (&mut inspector.redo, &mut inspector.undo) } else { (&mut inspector.undo, &mut inspector.redo) };
    let before = Disk::read(&state.project_root);
    if matches!(before, Disk::Quarantined(_)) { return; }
    let Some(value) = from.last() else { return; };
    match value.write(&state.project_root) {
        Ok(()) => { from.pop(); to.push(before); inspector.error = None; inspector.cycle.clear(); actions::reload_authored_catalog(app); }
        Err(error) => inspector.error = Some(error),
    }
}

pub(crate) fn build(tree: &mut UiTree, pane: UiNodeId, app: &App, state: &EditorState) {
    let inspector = state.localization_authoring.settings.borrow();
    let disk = Disk::read(&state.project_root);
    let settings = disk.value();
    let root = ui::column(tree, pane, "LocalizationSettingsContent", pk::CLEAR);
    let writable = !state.is_playing && !matches!(disk, Disk::Quarantined(_));
    ui::label(tree, root, "LocalizationSettingsContent::heading", "Localization", ui::CYAN);
    let (badge, color) = match &disk {
        Disk::Legacy => ("Legacy Default (Unsaved)", pk::INFO),
        Disk::Saved(_) if !inspector.cycle.is_empty() => ("Fallback Cycle Blocked", pk::ERR),
        Disk::Saved(_) => ("Configured · Saved", pk::OK),
        Disk::Quarantined(_) => ("Config Error (Quarantined)", pk::ERR),
    };
    ui::label(tree, root, "ProjLocStateBadge", badge, color);
    if let Disk::Quarantined(error) = &disk { ui::label(tree, root, "ProjLocStateBadge::detail", error, pk::ERR); }
    if let Some(error) = &inspector.error { ui::label(tree, root, "ProjLocStateBadge::editError", error, pk::ERR); }
    if state.is_playing { ui::label(tree, root, "ProjLocStateBadge::play", "Read only during Play", pk::PINK); }
    if matches!(disk, Disk::Legacy) { ui::button(tree, state, root, "ProjLocInitBtn", "Initialize Localization Settings", pk::PINK, writable); }
    if matches!(disk, Disk::Quarantined(_)) {
        ui::button(tree, state, root, "ProjLocReloadDiskBtn", "Reload Disk", pk::TEXT, true);
        ui::button(tree, state, root, "ProjLocResetDefaultBtn", "Reset Default", pk::PINK, !state.is_playing);
        return;
    }
    let row = kit::row(tree, "ProjLocHistory", 23.0, 4.0, [0.0; 2]);
    tree.add_child(root, row);
    ui::button(tree, state, row, "ProjLocUndoBtn", "Undo", pk::TEXT, writable && !inspector.undo.is_empty());
    ui::button(tree, state, row, "ProjLocRedoBtn", "Redo", pk::TEXT, writable && !inspector.redo.is_empty());
    let sections = kit::row(tree, "ProjLocSections", 23.0, 4.0, [0.0; 2]);
    tree.add_child(root, sections);
    for (index, name) in ["Languages", "Fallbacks", "Tables"].into_iter().enumerate() {
        ui::button(tree, state, sections, &format!("ProjLocSection_{index}"), name, if inspector.section == index { ui::CYAN } else { pk::TEXT }, true);
    }
    match inspector.section {
        0 => languages(tree, root, state, &settings, &inspector, writable),
        1 => chains(tree, root, state, &settings, &inspector, writable),
        _ => tables(tree, root, app, state, &settings, &inspector, writable),
    }
}

fn locale_at(settings: &Settings, index: usize) -> &str { &settings.supported_locales[index.min(settings.supported_locales.len() - 1)] }

fn languages(tree: &mut UiTree, root: UiNodeId, state: &EditorState, value: &Settings, inspector: &Inspector, writable: bool) {
    ui::button(tree, state, root, "Drop_ProjLocDefault", &format!("Default Locale · {}", value.default_locale), ui::CYAN, writable);
    let policy = match value.startup_policy { StartupLocalePolicy::DefaultLocale => "Default Locale (Deterministic)", StartupLocalePolicy::SavedUserPreferenceOrDefault => "Saved User Preference Or Default" };
    ui::button(tree, state, root, "Drop_ProjLocStartupPolicy", policy, pk::TEXT, writable);
    ui::button(tree, state, root, "Btn_ProjLocClearUserSave", "Clear Save/localization_user.ron", pk::TEXT, writable && state.project_root.join(USER_LOCALE_REL_PATH).is_file());
    let (tag, focused) = actions::field_value(state, "Input_ProjLocAddTag", "");
    let normalized = normalize_locale_tag(tag);
    ui::input(tree, state, root, "Input_ProjLocAddTag", "", "New language tag", focused && normalized.is_err(), writable);
    if focused { ui::label(tree, root, "ProjLocAddTag::normalized", &normalized.as_ref().map_or_else(|error| error.clone(), |tag| format!("Normalized BCP-47: {tag}")), if normalized.is_ok() { pk::OK } else { pk::ERR }); }
    ui::button(tree, state, root, "Btn_ProjLocAddLocale", "+ Add", pk::PINK, writable && normalized.as_ref().is_ok_and(|tag| !value.supported_locales.contains(tag)));
    locale_row(tree, state, root, value, inspector, writable);
}

fn locale_row(tree: &mut UiTree, state: &EditorState, root: UiNodeId, settings: &Settings, inspector: &Inspector, writable: bool) {
    let tag = locale_at(settings, inspector.locale);
    let row = kit::row(tree, "ProjLocLanguageRow", 23.0, 3.0, [0.0; 2]);
    tree.add_child(root, row);
    ui::button(tree, state, row, "ProjLocLocalePrev", "‹", pk::TEXT, settings.supported_locales.len() > 1);
    ui::label(tree, row, "ProjLocLanguageRow::tag", tag, ui::CYAN);
    ui::button(tree, state, row, "ProjLocLocaleNext", "›", pk::TEXT, settings.supported_locales.len() > 1);
    if inspector.section == 0 {
        ui::button(tree, state, row, "ProjLocLocaleUp", "↑", pk::TEXT, writable && inspector.locale > 0);
        ui::button(tree, state, row, "ProjLocLocaleDown", "↓", pk::TEXT, writable && inspector.locale + 1 < settings.supported_locales.len());
        ui::button(tree, state, row, "ProjLocLocaleRemove", "✕", pk::TEXT, writable && tag != settings.default_locale);
    }
}

fn chains(tree: &mut UiTree, root: UiNodeId, state: &EditorState, settings: &Settings, inspector: &Inspector, writable: bool) {
    let root = ui::column(tree, root, "ProjLocFallbackSection", pk::INPUT);
    locale_row(tree, state, root, settings, inspector, false);
    let tag = locale_at(settings, inspector.locale);
    let chain = settings.fallback_chains.get(tag).map_or_else(Vec::new, |chain| chain.clone());
    let index = inspector.table.min(chain.len().saturating_sub(1));
    ui::label(tree, root, "ProjLocFallbackSection::summary", &if chain.is_empty() { "No explicit fallbacks".into() } else { chain.join(" → ") }, pk::INFO);
    for (index, edge) in inspector.cycle.windows(2).enumerate() {
        ui::label(tree, root, &format!("ProjLocFallbackSection::cycleEdge{index}"), &format!("{} → {}", edge[0], edge[1]), pk::ERR);
    }
    if let Some(candidate) = chain.get(index) {
        let row = kit::row(tree, "ProjLocFallbackSection::order", 23.0, 3.0, [0.0; 2]);
        tree.add_child(root, row);
        ui::button(tree, state, row, "ProjLocTablePrev", "‹", pk::TEXT, index > 0);
        ui::label(tree, row, "ProjLocFallbackSection::candidate", candidate, pk::TEXT);
        ui::button(tree, state, row, "ProjLocTableNext", "›", pk::TEXT, index + 1 < chain.len());
        ui::button(tree, state, row, "ProjLocChainUp", "↑", pk::TEXT, writable && index > 0);
        ui::button(tree, state, row, "ProjLocChainDown", "↓", pk::TEXT, writable && index + 1 < chain.len());
        ui::button(tree, state, row, "ProjLocChainRemove", "✕", pk::TEXT, writable);
    }
    ui::input(tree, state, root, &format!("Input_ProjLocChain_{tag}"), "", "Fallback tag", false, writable);
    ui::button(tree, state, root, &format!("Btn_ProjLocChainAdd_{tag}"), "+ Add Fallback", pk::PINK, writable);
    ui::label(tree, root, "ProjLocFallbackSection::implicit", "Parent tags and Default Locale follow the explicit chain", pk::MUTED);
}

fn tables(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, settings: &Settings, inspector: &Inspector, writable: bool) {
    let root = ui::column(tree, parent, "ProjLocTablesList", pk::INPUT);
    if writable { ui::label(tree, root, "ProjLocTablesList::drop", "Drop a String Table here to register it", pk::MUTED); }
    let count = settings.tables.len();
    let index = inspector.table.min(count.saturating_sub(1));
    if let Some(reference) = settings.tables.get(index) {
        let missing = actions::catalog(&app.world).and_then(|catalog| catalog.tables.resolve(reference)).is_none();
        ui::label(tree, root, "ProjLocTablesList::table", &format!("{}/{} · {}{}", index + 1, count, if missing { "Missing · " } else { "" }, reference.path), if missing { pk::ERR } else { ui::CYAN });
        let row = kit::row(tree, "ProjLocTablesList::order", 23.0, 3.0, [0.0; 2]);
        tree.add_child(root, row);
        for (id, text, enabled) in [("ProjLocTablePrev", "‹", index > 0), ("ProjLocTableNext", "›", index + 1 < count), ("ProjLocTableUp", "↑", writable && index > 0), ("ProjLocTableDown", "↓", writable && index + 1 < count), ("ProjLocTablePing", "Locate", !missing), ("ProjLocTableRemove", "✕", writable)] {
            ui::button(tree, state, row, id, text, pk::TEXT, enabled);
        }
    } else { ui::label(tree, root, "ProjLocTablesList::empty", "No registered tables", pk::MUTED); }
    let next = actions::catalog(&app.world).and_then(|catalog| catalog.tables.sources().iter().find(|source| !settings.tables.iter().any(|reference| catalog.tables.resolve(reference).is_some_and(|table| table.guid == source.guid))));
    if let Some(source) = next { ui::button(tree, state, root, "Btn_ProjLocTableAdd", &format!("+ Register {}", source.table.table_name), pk::PINK, writable); }
}

pub(crate) fn table_drag_source(tree: &UiTree, state: &EditorState, [x, y]: [f32; 2]) -> Option<std::path::PathBuf> {
    if !active(state) || state.is_playing || state.localization_authoring.settings.borrow().section != 2 { return None; }
    let project = crate::workspace::find_rect(tree, &crate::project_panel::project_grid_id(state))?;
    if !project.contains(x, y) { return None; }
    tree.iter().find_map(|(_, node)| {
        if !node.name.starts_with("ProjItem_") || !node.computed_rect.contains(x, y) { return None; }
        let asset = crate::canvas_ops::project_drag_asset(state, &node.name)?;
        (!asset.is_dir && actions::is_table(&asset.path)).then_some(asset.path)
    })
}

pub(crate) fn drop_table(tree: &UiTree, state: &mut EditorState, app: &mut App, [x, y]: [f32; 2], path: &Path) -> bool {
    if !active(state) || state.is_playing || !actions::is_table(path) || crate::controls_ctx::region_at(tree, x, y, &["ProjLocTablesList"]).is_none() { return false; }
    let relative = state.rel_path(path);
    let Some(catalog) = actions::catalog(&app.world) else { return true; };
    let Some(source) = catalog.tables.sources().iter().find(|source| source.path == relative) else { return true; };
    let reference = source.reference();
    let registered = catalog.settings.tables.iter().any(|entry| catalog.tables.resolve(entry).is_some_and(|table| table.guid == source.guid));
    if !registered { commit(state, app, |settings| settings.tables.push(reference), false); }
    true
}

pub(crate) fn field(id: &str, text: &str, state: &mut EditorState, app: &mut App) {
    if text.is_empty() || state.is_playing { return; }
    let tag = match normalize_locale_tag(text) {
        Ok(tag) => tag,
        Err(error) => {
            let inspector = state.localization_authoring.settings.get_mut();
            inspector.error = Some(error);
            inspector.cycle.clear();
            return;
        }
    };
    if id == "Input_ProjLocAddTag" {
        commit(state, app, |value| if !value.supported_locales.contains(&tag) { value.supported_locales.push(tag); }, false);
    } else if let Some(owner) = id.strip_prefix("Input_ProjLocChain_") {
        let current = Disk::read(&state.project_root).value();
        let mut cycle = vec![owner.to_owned()];
        if fallback_path(&current, &tag, owner, &mut BTreeSet::new(), &mut cycle) {
            let inspector = state.localization_authoring.settings.get_mut();
            inspector.error = Some(format!("CyclicLocaleChain: {}", cycle.join(" → ")));
            inspector.cycle = cycle;
            return;
        }
        commit(state, app, |value| {
            let chain = value.fallback_chains.entry(owner.into()).or_default();
            if !chain.contains(&tag) { chain.push(tag); }
        }, false);
    }
}

fn fallback_path(settings: &Settings, tag: &str, target: &str, visited: &mut BTreeSet<String>, path: &mut Vec<String>) -> bool {
    if !visited.insert(tag.to_owned()) { return false; }
    path.push(tag.to_owned());
    if tag == target || settings.fallback_chains.get(tag).is_some_and(|chain| chain.iter().any(|next| fallback_path(settings, next, target, visited, path))) {
        return true;
    }
    path.pop();
    false
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == "SettingsCat_Localization" || id == "Btn_LocTraceOpenSettings" {
        open(state);
        if id == "Btn_LocTraceOpenSettings" {
            let settings = Disk::read(&state.project_root).value();
            let inspector = state.localization_authoring.settings.get_mut();
            inspector.section = 1;
            inspector.locale = settings.supported_locales.iter().position(|tag| tag == actions::locale(&app.world)).unwrap_or(0);
            inspector.table = 0;
        }
        return true;
    }
    if !active(state) || !id.contains("ProjLoc") { return false; }
    let config = Disk::read(&state.project_root).value();
    let inspector = state.localization_authoring.settings.get_mut();
    let index = inspector.locale.min(config.supported_locales.len() - 1);
    let tag = locale_at(&config, index).to_owned();
    let table = inspector.table;
    let writable = !state.is_playing;
    match id {
        "ProjLocReloadDiskBtn" => { inspector.error = None; inspector.cycle.clear(); }
        "ProjLocUndoBtn" | "ProjLocRedoBtn" => history(state, app, id == "ProjLocRedoBtn"),
        "ProjLocInitBtn" => commit(state, app, |_| {}, false),
        "ProjLocResetDefaultBtn" => commit(state, app, |value| *value = Settings::default(), true),
        "Drop_ProjLocDefault" => commit(state, app, |settings| {
            let current = settings.supported_locales.iter().position(|locale| *locale == settings.default_locale).unwrap_or(0);
            settings.default_locale = settings.supported_locales[(current + 1) % settings.supported_locales.len()].clone();
        }, false),
        "Drop_ProjLocStartupPolicy" => commit(state, app, |settings| settings.startup_policy = match settings.startup_policy {
            StartupLocalePolicy::DefaultLocale => StartupLocalePolicy::SavedUserPreferenceOrDefault,
            StartupLocalePolicy::SavedUserPreferenceOrDefault => StartupLocalePolicy::DefaultLocale,
        }, false),
        "Btn_ProjLocClearUserSave" if writable => inspector.error = remove(&state.project_root.join(USER_LOCALE_REL_PATH)).err(),
        "ProjLocLocalePrev" => { inspector.locale = (index + config.supported_locales.len() - 1) % config.supported_locales.len(); inspector.table = 0; }
        "ProjLocLocaleNext" => { inspector.locale = (index + 1) % config.supported_locales.len(); inspector.table = 0; }
        "ProjLocLocaleUp" if index > 0 => commit(state, app, |value| value.supported_locales.swap(index, index - 1), false),
        "ProjLocLocaleDown" if index + 1 < config.supported_locales.len() => commit(state, app, |value| value.supported_locales.swap(index, index + 1), false),
        "ProjLocLocaleRemove" if tag != config.default_locale => commit(state, app, |value| { value.supported_locales.remove(index); }, false),
        "ProjLocTablePrev" => inspector.table = table.saturating_sub(1),
        "ProjLocTableNext" => inspector.table += 1,
        "ProjLocChainUp" | "ProjLocChainDown" | "ProjLocChainRemove" => commit(state, app, |value| if let Some(chain) = value.fallback_chains.get_mut(&tag) { reorder(chain, table, id); }, false),
        "ProjLocTableUp" | "ProjLocTableDown" | "ProjLocTableRemove" => commit(state, app, |value| reorder(&mut value.tables, table, id), false),
        "ProjLocTablePing" => if let Some(source) = config.tables.get(table).and_then(|reference| actions::catalog(&app.world)?.tables.resolve(reference)) {
            if actions::open_table(state, source, None) {
                state.active_modal = ActiveModal::None;
            }
        },
        "Btn_ProjLocTableAdd" => if let Some(reference) = actions::catalog(&app.world).and_then(|catalog| catalog.tables.sources().iter().find(|source| {
            !config.tables.iter().any(|reference| catalog.tables.resolve(reference).is_some_and(|table| table.guid == source.guid))
        })).map(|source| source.reference()) { commit(state, app, |value| value.tables.push(reference), false); },
        "Input_ProjLocAddTag" if writable => actions::focus_field(state, id, String::new()),
        "Btn_ProjLocAddLocale" if writable => { actions::finish_field(state, app); }
        _ => {
            if let Some(section) = id.strip_prefix("ProjLocSection_").and_then(|index| index.parse::<usize>().ok()).filter(|index| *index < 3) {
                inspector.section = section;
                inspector.table = 0;
            } else if writable && id.starts_with("Input_ProjLocChain_") { actions::focus_field(state, id, String::new()); }
            else if writable && id.starts_with("Btn_ProjLocChainAdd_") { actions::finish_field(state, app); }
            else { return false; }
        }
    }
    true
}

fn reorder<T>(items: &mut Vec<T>, index: usize, id: &str) {
    if items.is_empty() { return; }
    let index = index.min(items.len() - 1);
    if id.ends_with("Remove") { items.remove(index); }
    else if id.ends_with("Up") && index > 0 { items.swap(index, index - 1); }
    else if id.ends_with("Down") && index + 1 < items.len() { items.swap(index, index + 1); }
}
