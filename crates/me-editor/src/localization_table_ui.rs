//! String table authoring drafts are independent of the scene transaction log.

use crate::{kit, localization_actions as actions, localization_ui as ui, state::{EditorState, FocusPanel}, theme_ext::pk};
use me_app::App;
use me_asset::string_table::{StringTableAsset as Table, StringTableIndex, StringTableEntry, StringTableSource, valid_entry_key, visit_template};
use me_ecs::Entity;
use me_scene::LocalizedTextBinding;
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{collections::BTreeSet, path::{Path, PathBuf}};

#[path = "localization_table_ui_csv.rs"]
mod csv;
#[path = "localization_table_ui_plural.rs"]
mod plural;
#[path = "localization_table_ui_xliff.rs"]
mod xliff;

const SEARCH: &str = "LocTableSearchInput";
const PAGE: usize = 4;

#[derive(Default)]
pub(crate) struct Inspector {
    pub(crate) reveal: Option<u64>,
    path: PathBuf,
    draft: Option<Draft>,
    error: Option<String>,
    search: String,
    locale: Option<String>,
    locale_source: Option<String>,
    xliff: xliff::Languages,
    filter: usize,
    page: usize,
    expanded_plurals: BTreeSet<(u64, String)>,
    pending_leave: Option<crate::project_panel::hit::Deferred>,
    revision: Option<u64>,
}

struct Draft { applied: Table, author: Table, undo: Vec<Table>, redo: Vec<Table> }

impl Draft {
    fn new(applied: Table) -> Self { Self { author: applied.clone(), applied, undo: Vec::new(), redo: Vec::new() } }
    fn edit(&mut self, edit: impl FnOnce(&mut Table)) {
        let before = self.author.clone();
        edit(&mut self.author);
        if self.author == before { return; }
        self.undo.push(before);
        if self.undo.len() > 64 { self.undo.remove(0); }
        self.redo.clear();
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(before) = from.pop() { to.push(std::mem::replace(&mut self.author, before)); }
    }
}

fn load(path: &Path) -> Result<Table, String> {
    StringTableIndex::read(&path.to_string_lossy(), path).map(|source| source.table).map_err(|error| error.to_string())
}

impl Inspector {
    pub(crate) fn edit_locale(&mut self, source: &StringTableSource, locale: &str) { self.locale = Some(locale.into()); self.locale_source = Some(source.path.clone()); }

    fn read(&mut self, path: &Path) {
        match load(path) {
            Ok(table) => { self.draft = Some(Draft::new(table)); self.error = None; }
            Err(error) => { self.draft = None; self.error = Some(error); }
        }
        self.path = path.to_owned();
    }
}

pub(crate) fn active(state: &EditorState) -> bool {
    !state.inspector_locked && state.selected_asset.as_deref().is_some_and(actions::is_table) && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets)
}

fn edited_table(state: &EditorState, author: &Table) -> Table {
    let mut value = author.clone();
    let (name, focused) = actions::field_value(state, "LocTableNameInput", &author.table_name);
    if focused { value.table_name = name.to_owned(); }
    for entry in &mut value.entries {
        let id = format!("LocEntryKeyInput_{}", entry.entry_id);
        let (key, focused) = actions::field_value(state, &id, &entry.key);
        if focused { entry.key = key.to_owned(); }
        let (comment, focused) = actions::field_value(state, &format!("LocEntryCommentInput_{}", entry.entry_id), &entry.comment);
        if focused { entry.comment = comment.to_owned(); }
        if let Some((_, locale, text)) = actions::translation_field(state).filter(|(id, _, _)| *id == entry.entry_id) { entry.translations.insert(locale.into(), text.into()); }
        plural::apply_live_edit(state, entry);
    }
    value
}

fn params(value: &str) -> Result<BTreeSet<String>, usize> {
    let mut params = BTreeSet::new();
    visit_template(value, |_| {}, |name| { params.insert(name.to_owned()); })?;
    Ok(params)
}

fn translation<'a>(entry: &'a StringTableEntry, locale: &str) -> &'a str { entry.translations.get(locale).map_or("", String::as_str) }

fn table_locales<'a>(app: &'a App, table: &'a Table) -> Vec<&'a str> {
    let mut locales: Vec<_> = actions::catalog(&app.world).map_or_else(|| vec!["en-US"], |catalog| catalog.settings.supported_locales.iter().map(String::as_str).collect());
    let extra: BTreeSet<_> = table.entries.iter().flat_map(|entry| entry.translations.keys().map(String::as_str)).filter(|tag| !locales.contains(tag)).collect();
    locales.extend(extra);
    locales
}

fn matching<'a>(state: &EditorState, inspector: &Inspector, table: &'a Table, default: &str, locale: &str) -> Vec<&'a StringTableEntry> {
    let (query, _) = actions::field_value(state, SEARCH, &inspector.search);
    let query = query.to_lowercase();
    table.entries.iter().filter(|entry| {
        if inspector.reveal == Some(entry.entry_id) { return true; }
        let key = format!("{} #{} {} {}", entry.key, entry.entry_id, translation(entry, default), translation(entry, locale)).to_lowercase();
        query.split_whitespace().all(|term| key.contains(term)) && match inspector.filter {
            1 => translation(entry, locale).is_empty(),
            2 => !valid_entry_key(&entry.key) || entry.translations.values().any(|value| params(value).is_err()) || plural::has_syntax_error(entry),
            3 => params(translation(entry, locale)).ok() != params(translation(entry, default)).ok(),
            _ => true,
        }
    }).collect()
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, path: &Path, width: f32, height: f32) -> UiNodeId {
    let root = tree.spawn("StringTableInspector", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), clip_children: true, ..Default::default() });
    let mut inspector = state.localization_authoring.table.borrow_mut();
    if inspector.path != path {
        let reveal = inspector.reveal;
        let locale = inspector.locale.take().filter(|_| inspector.locale_source.as_ref().is_some_and(|source| path.ends_with(source)));
        *inspector = Inspector { reveal, locale, ..Default::default() };
        inspector.read(path);
    }
    let revision = app.world.get_resource::<me_script::localization_api::LocalizationRuntime>().map(|runtime| runtime.table_revision);
    if inspector.revision != revision {
        if inspector.revision.is_some() && inspector.draft.as_ref().is_none_or(|draft| draft.applied == draft.author) { inspector.read(path); }
        inspector.revision = revision;
    }
    let Some(draft) = &inspector.draft else {
        ui::label(tree, root, "StringTableInspector::error", inspector.error.as_deref().unwrap_or("Missing table"), pk::ERR);
        ui::button(tree, state, root, "LocTableRevertBtn", "Reload", pk::TEXT, true);
        return root;
    };
    let table = edited_table(state, &draft.author);
    let editable = !state.is_playing;
    let error = table.clone().normalized().err();
    let catalog = actions::catalog(&app.world);
    let default = catalog.map_or("en-US", |catalog| catalog.settings.default_locale.as_str());
    let locales = table_locales(app, &table);
    let locale = inspector.locale.as_deref().filter(|tag| locales.contains(tag)).unwrap_or_else(|| actions::locale(&app.world));
    let mut rows = matching(state, &inspector, &table, default, locale);
    let page = inspector.reveal.and_then(|id| rows.iter().position(|entry| entry.entry_id == id)).map_or(inspector.page, |index| {
        let page = index / PAGE;
        rows[page * PAGE..=index].rotate_right(1);
        page
    }).min(rows.len().saturating_sub(1) / PAGE);
    let heading = ui::column(tree, root, "LocTableHeader", pk::SIDE);
    ui::label(tree, heading, "LocTableHeader::title", &format!("{} · String Table", table.table_name), ui::CYAN);
    let relative = state.rel_path(path);
    if let Some(source) = catalog.and_then(|catalog| catalog.tables.sources().iter().find(|source| source.path == relative)) {
        let registered = catalog.is_some_and(|catalog| catalog.settings.tables.iter().any(|reference| catalog.tables.resolve(reference).is_some_and(|table| table.guid == source.guid)));
        let guid = source.guid.to_string();
        ui::label(tree, heading, "LocTableHeader::identity", &format!("GUID {} · {}", &guid[..8], if registered { "In Project" } else { "Unregistered" }), pk::MUTED);
    }
    ui::input(tree, state, heading, "LocTableNameInput", &table.table_name, "Table Name", false, editable);
    ui::label(tree, heading, "LocTableStateBadge", if table == draft.applied { "Applied" } else { "● Unapplied" }, if table == draft.applied { pk::OK } else { pk::WARN });
    if state.is_playing { ui::label(tree, heading, "LocTableHeader::readonly", "Read only during Play", pk::PINK); }
    let toolbar = kit::row(tree, "LocTableToolbar", 23.0, 4.0, [0.0; 2]);
    tree.add_child(heading, toolbar);
    ui::button(tree, state, toolbar, "LocTableRevertBtn", "Revert", pk::TEXT, editable && table != draft.applied);
    ui::button(tree, state, toolbar, "LocTableApplyBtn", "Apply", pk::PINK, editable && error.is_none() && table != draft.applied);
    let history = kit::row(tree, "LocTableHistory", 23.0, 4.0, [0.0; 2]);
    tree.add_child(heading, history);
    ui::button(tree, state, history, "LocTableUndoBtn", "Undo", pk::TEXT, editable && !draft.undo.is_empty());
    ui::button(tree, state, history, "LocTableRedoBtn", "Redo", pk::TEXT, editable && !draft.redo.is_empty());
    csv::toolbar(tree, state, heading, error.is_none());
    xliff::toolbar(tree, app, state, &inspector, heading, &table, error.is_none());
    if let Some(error) = error.as_ref() { ui::label(tree, heading, "LocTableHeader::validation", &error.to_string(), pk::ERR); }
    if let Some(error) = inspector.error.as_deref() { ui::label(tree, heading, "LocTableHeader::error", error, pk::ERR); }
    if inspector.pending_leave.is_some() {
        let banner = ui::column(tree, heading, "LocTableUnsavedBanner", pk::INPUT);
        ui::label(tree, banner, "LocTableUnsavedBanner::label", "Unsaved String Table changes", pk::WARN);
        ui::button(tree, state, banner, "LocTableApplyLeaveBtn", "Apply & Leave", pk::PINK, editable && error.is_none());
        let row = kit::row(tree, "LocTableUnsavedBanner::actions", 23.0, 4.0, [0.0; 2]);
        tree.add_child(banner, row);
        ui::button(tree, state, row, "LocTableDiscardLeaveBtn", "Discard", pk::ERR, editable);
        ui::button(tree, state, row, "LocTableStayBtn", "Stay", pk::TEXT, true);
    }
    ui::input(tree, state, heading, SEARCH, &inspector.search, "Search entries", false, true);
    let filters = ["All", "Untranslated in Active", "Syntax Errors", "Param Mismatch"];
    let filters_row = kit::row(tree, "LocTableFilters", 23.0, 4.0, [0.0; 2]);
    tree.add_child(heading, filters_row);
    ui::button(tree, state, filters_row, "Drop_LocTableFilter", filters[inspector.filter], pk::TEXT, true);
    ui::button(tree, state, filters_row, "Drop_LocTableLocaleCol", locale, pk::TEXT, true);
    ui::button(tree, state, heading, "LocTableAddEntryBtn", "+ Add Entry", pk::TEXT, editable);
    let paging = kit::row(tree, "LocTablePaging", 23.0, 2.0, [0.0; 2]);
    tree.add_child(heading, paging);
    ui::button(tree, state, paging, "LocTablePrevBtn", "‹", pk::TEXT, page > 0);
    ui::label(tree, paging, "LocTablePaging::number", &format!("{} / {}", page + 1, rows.len().saturating_sub(1) / PAGE + 1), pk::MUTED);
    ui::button(tree, state, paging, "LocTableNextBtn", "›", pk::TEXT, (page + 1) * PAGE < rows.len());
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { height: Some(0.0), flex_grow: 1.0, clip_children: true, ..Default::default() });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, -state.insp_scroll]), width: Some(width), padding: 8.0, gap: 3.0, direction: FlexDir::Column, ..Default::default() });
    tree.add_child(root, body);
    tree.add_child(body, content);
    for entry in rows.into_iter().skip(page * PAGE).take(PAGE) { entry_card(tree, app, state, content, &table, entry, default, locale, inspector.reveal == Some(entry.entry_id), &inspector.expanded_plurals); }
    inspector.page = page;
    root
}

fn entry_card(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, table: &Table, entry: &StringTableEntry, default: &str, locale: &str, highlight: bool, expanded_plurals: &BTreeSet<(u64, String)>) {
    let id = entry.entry_id;
    let card = ui::column(tree, parent, &format!("LocEntry_{id}"), if highlight { pk::SEL } else { pk::INPUT });
    let editable = !state.is_playing;
    let row = kit::row(tree, format!("LocEntry_{id}::title"), 23.0, 2.0, [0.0; 2]);
    tree.add_child(card, row);
    ui::label(tree, row, &format!("LocEntry_{id}::id"), &format!("#{id}"), ui::CYAN);
    ui::button(tree, state, row, &format!("Btn_LocEntryFindUsages_{id}"), "Locate", pk::TEXT, true);
    ui::button(tree, state, row, &format!("Btn_LocEntryDelete_{id}"), "Delete", pk::ERR, editable);
    let duplicate = table.entries.iter().any(|other| other.entry_id != id && other.key == entry.key);
    let invalid = !valid_entry_key(&entry.key);
    ui::input(tree, state, card, &format!("LocEntryKeyInput_{id}"), &entry.key, "Entry key", invalid || duplicate, editable);
    if invalid || duplicate { ui::label(tree, card, &format!("LocEntry_{id}::keyError"), if invalid { "InvalidEntryKey" } else { "DuplicateEntryKey" }, pk::ERR); }
    ui::input(tree, state, card, &format!("LocEntryCommentInput_{id}"), &entry.comment, "Comment", false, editable);
    for language in std::iter::once(default).chain((locale != default).then_some(locale)) {
        let value = translation(entry, language);
        let placeholder = if value.is_empty() {
            let fallback = actions::catalog(&app.world).and_then(|catalog| catalog.candidates(language).into_iter().find_map(|(level, tag)| {
                let text = translation(entry, tag);
                (!text.is_empty()).then_some((level, tag, text))
            }));
            fallback.map_or_else(|| format!("{language} · Untranslated"), |(level, tag, text)| format!("Empty · L{level} {tag}: {text}"))
        } else { language.to_owned() };
        let validation = params(value);
        ui::input(tree, state, card, &format!("LocEntryValueInput_{id}_{language}"), value, &placeholder, validation.is_err(), editable);
        match validation {
            Err(offset) => { ui::label(tree, card, &format!("LocEntrySyntaxErr_{id}"), &format!("Byte {offset}: use {{name}}, {{{{ or }}}}"), pk::ERR); }
            Ok(names) => {
                if language != default && !value.is_empty() && let Ok(expected) = params(translation(entry, default)) && names != expected {
                    let missing = expected.difference(&names).map(|name| format!("{{{name}}}")).collect::<Vec<_>>().join(" ");
                    let extra = names.difference(&expected).map(|name| format!("{{{name}}}")).collect::<Vec<_>>().join(" ");
                    let detail = match (missing.is_empty(), extra.is_empty()) {
                        (true, _) => format!("Extra {extra} compared with {default}"),
                        (_, true) => format!("Missing {missing} from {default}"),
                        _ => format!("Missing {missing} · Extra {extra}"),
                    };
                    ui::label(tree, card, &format!("LocEntry_{id}::paramMismatch"), &detail, pk::WARN);
                }
                if !names.is_empty() { ui::label(tree, card, &format!("LocEntry_{id}::{language}Params"), &names.into_iter().map(|name| format!("{{{name}}}")).collect::<Vec<_>>().join(" "), ui::CYAN); }
            }
        }
        plural::render_section(tree, state, card, entry, language, expanded_plurals, editable);
    }
}

pub(crate) fn field(id: &str, value: &str, state: &mut EditorState) {
    let inspector = state.localization_authoring.table.get_mut();
    if id == SEARCH { inspector.search = value.into(); inspector.page = 0; inspector.reveal = None; return; }
    if state.is_playing { return; }
    let Some(draft) = &mut inspector.draft else { return; };
    if id == "LocTableNameInput" { draft.edit(|table| table.table_name = value.into()); return; }
    if plural::apply_field(id, value, draft) { return; }
    for prefix in ["LocEntryKeyInput_", "LocEntryCommentInput_", "LocEntryValueInput_"] {
        let Some(suffix) = id.strip_prefix(prefix) else { continue; };
        let (entry, locale) = suffix.split_once('_').unwrap_or((suffix, ""));
        let Ok(entry_id) = entry.parse::<u64>() else { continue; };
        draft.edit(|table| if let Some(entry) = table.entries.iter_mut().find(|entry| entry.entry_id == entry_id) {
            match prefix {
                "LocEntryKeyInput_" => entry.key = value.into(),
                "LocEntryCommentInput_" => entry.comment = value.into(),
                _ => { entry.translations.insert(locale.into(), value.into()); }
            }
        });
        break;
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !active(state) { return false; }
    if csv::command(id, state, app) || xliff::command(id, state, app) { return true; }
    if id == SEARCH {
        let value = state.localization_authoring.table.get_mut().search.clone();
        actions::focus_field(state, id, value);
        return true;
    }
    let inspector = state.localization_authoring.table.get_mut();
    match id {
        "Drop_LocTableFilter" => { inspector.filter = (inspector.filter + 1) % 4; inspector.reveal = None; inspector.page = 0; }
        "Drop_LocTableLocaleCol" => if let Some(draft) = &inspector.draft {
            let locales = table_locales(app, &draft.author);
            let current = inspector.locale.as_deref().unwrap_or_else(|| actions::locale(&app.world));
            if !locales.is_empty() {
                let next = locales.iter().position(|tag| *tag == current).map_or(0, |index| (index + 1) % locales.len());
                inspector.locale = Some(locales[next].into());
            }
        },
        "LocTablePrevBtn" => { inspector.page = inspector.page.saturating_sub(1); inspector.reveal = None; state.insp_scroll = 0.0; }
        "LocTableNextBtn" => { inspector.page += 1; inspector.reveal = None; state.insp_scroll = 0.0; }
        "LocTableRevertBtn" if !state.is_playing => {
            let Some(path) = state.selected_asset.as_ref() else { return true; };
            inspector.read(path);
        }
        "LocTableApplyBtn" if !state.is_playing => {
            let Some(draft) = &mut inspector.draft else { return true; };
            let result = (|| {
                if load(&inspector.path)? != draft.applied { return Err("String table changed on disk. Revert before applying.".into()); }
                if draft.author == draft.applied { return Ok(false); }
                draft.author.save(&inspector.path).map_err(|error| error.to_string())?;
                *draft = Draft::new(load(&inspector.path)?);
                Ok(true)
            })();
            if matches!(result, Ok(true)) { actions::reload_authored_catalog(app); }
            inspector.error = result.err();
        }
        "LocTableAddEntryBtn" if !state.is_playing => {
            if let Some(draft) = &mut inspector.draft {
                let mut created = None;
                draft.edit(|value| if let Ok(entry) = value.add_entry() { created = Some((entry.entry_id, entry.key.clone())); });
                inspector.reveal = created.as_ref().map(|(id, _)| *id);
                if let Some((id, key)) = created { state.insp_scroll = 0.0; actions::select_field(state, &format!("LocEntryKeyInput_{id}"), key); }
            }
        }
        "LocTableUndoBtn" | "LocTableRedoBtn" if !state.is_playing => if let Some(draft) = &mut inspector.draft { draft.history(id == "LocTableRedoBtn"); },
        _ => {
            if plural::toggle_command(id, &mut inspector.expanded_plurals) { return true; }
            if let Some(entry_id) = id.strip_prefix("Btn_LocEntryFindUsages_").and_then(|id| id.parse::<u64>().ok()) { find_usages(state, app, entry_id); return true; }
            if state.is_playing { return false; }
            if let Some(entry_id) = id.strip_prefix("Btn_LocEntryDelete_").and_then(|id| id.parse::<u64>().ok()) {
                if let Some(draft) = &mut inspector.draft { draft.edit(|table| table.entries.retain(|entry| entry.entry_id != entry_id)); }
                if inspector.reveal == Some(entry_id) { inspector.reveal = None; }
                return true;
            }
            let Some(draft) = &inspector.draft else { return false; };
            if id == "LocTableNameInput" {
                let name = draft.author.table_name.clone();
                actions::select_field(state, id, name);
                return true;
            }
            let value = plural::input_value(id, draft).or_else(|| draft.author.entries.iter().find_map(|entry| {
                let entry_id = entry.entry_id;
                if id == format!("LocEntryKeyInput_{entry_id}") { return Some(entry.key.clone()); }
                if id == format!("LocEntryCommentInput_{entry_id}") { return Some(entry.comment.clone()); }
                id.strip_prefix(&format!("LocEntryValueInput_{entry_id}_")).map(|locale| translation(entry, locale).to_owned())
            }));
            let Some(value) = value else { return false; };
            actions::focus_field(state, id, value);
        }
    }
    true
}

pub(crate) fn dirty_under(state: &EditorState, target: &Path) -> bool {
    let inspector = state.localization_authoring.table.borrow();
    inspector.path.starts_with(target) && inspector.draft.as_ref().is_some_and(|draft| draft.author != draft.applied)
}

pub(crate) fn guard_dynamic(id: &str, double: bool, state: &mut EditorState) -> bool {
    if !active(state) || !state.localization_authoring.table.get_mut().draft.as_ref().is_some_and(|draft| draft.author != draft.applied) { return false; }
    let asset = crate::canvas_ops::project_drag_asset(state, id).map(|asset| asset.path).or_else(|| {
        let index = id.strip_prefix("AssetRow_").or_else(|| id.strip_prefix("ProjDir_"))?.parse::<usize>().ok()?;
        state.asset_index.get(index).map(|asset| asset.path.clone())
    });
    let navigation = matches!(id, "AssetDir_Root" | "ProjDir_Root" | "HierSceneRoot") || ["Fav_", "Crumb_", "EntityRow_"].iter().any(|prefix| id.starts_with(prefix));
    if !navigation && (asset.is_none() || asset == state.selected_asset) { return false; }
    let action = crate::project_panel::hit::Deferred::click(state, id, double);
    state.localization_authoring.table.get_mut().pending_leave = Some(action);
    true
}

pub(crate) fn guard_project_context(state: &mut EditorState, context: &crate::project_panel::hit::Context) -> bool {
    if context.path() == state.selected_asset.as_deref() || !active(state)
        || !state.localization_authoring.table.get_mut().draft.as_ref().is_some_and(|draft| draft.author != draft.applied)
    {
        return false;
    }
    state.localization_authoring.table.get_mut().pending_leave = Some(crate::project_panel::hit::Deferred::Context(context.clone()));
    state.close_menus();
    true
}

pub(crate) fn stay(state: &mut EditorState) -> bool { state.localization_authoring.table.get_mut().pending_leave.take().is_some() }

pub(crate) fn leave_command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) -> bool {
    let action = match id {
        "LocTableStayBtn" => return stay(state),
        "LocTableApplyLeaveBtn" => "LocTableApplyBtn",
        "LocTableDiscardLeaveBtn" => "LocTableRevertBtn",
        _ => return false,
    };
    let Some(target) = state.localization_authoring.table.get_mut().pending_leave.clone() else { return false; };
    command(action, state, app);
    let inspector = state.localization_authoring.table.get_mut();
    if action == "LocTableApplyBtn" && inspector.error.is_some() { return true; }
    inspector.pending_leave = None;
    target.run(state, app, renderer);
    true
}

fn find_usages(state: &mut EditorState, app: &mut App, id: u64) {
    let Some(path) = &state.selected_asset else { return; };
    let Ok(source) = StringTableIndex::read(&state.rel_path(path), path) else { return; };
    let Some(catalog) = actions::catalog(&app.world) else { return; };
    let mut matches: Vec<Entity> = app.world.iter_entities().filter_map(|entity| {
        let binding = entity.get::<LocalizedTextBinding>()?;
        let (table, entry) = catalog.entry(binding.table.as_ref(), binding.entry_id, &binding.key)?;
        (table.guid == source.guid && entry.entry_id == id).then_some(entity.id())
    }).collect();
    matches.sort_by_key(|entity| entity.to_bits());
    if let Some(first) = matches.first().copied() { state.select_entity(Some(first), app); state.focus_panel = FocusPanel::Hierarchy; }
    state.log("INFO", format!("Used by {} UI element(s) in open scene", matches.len()));
}
