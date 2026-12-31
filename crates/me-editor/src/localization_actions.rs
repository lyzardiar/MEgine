//! Authoring commands and isolated text edits for Canvas localization.

use crate::{localization_settings_ui as settings, localization_table_ui as tables, localization_ui as ui, state::{EditorState, FocusPanel}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, string_table::{self, StringTableAsset, StringTableSource}};
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingSlot, LocalizedParamValue as Param, LocalizedTextBinding as Binding, StringTableRef, UiInputField, UiText, transaction::{CanvasComponentEdit as Edit, TransactionBatch}};
use me_script::localization_api::{Catalog, LocalizationRuntime};
use std::{cell::RefCell, path::Path};
use winit::keyboard::KeyCode;

#[derive(Default)]
pub(crate) struct Authoring {
    pub(crate) table: RefCell<tables::Inspector>,
    pub(crate) settings: RefCell<settings::Inspector>,
    pub(crate) picker: Option<Picker>,
    pub(crate) literal_open: bool,
    field: Option<Field>,
}

pub(crate) struct Picker {
    pub(crate) owner: Entity,
    pub(crate) option: Option<usize>,
    pub(crate) query: String,
    pub(crate) index: usize,
    pub(crate) selecting_table: bool,
    pub(crate) param: Option<String>,
}

struct Field { id: String, value: String, original: String, replace: bool, owner: Option<Entity> }

#[derive(Clone, Debug)]
pub(crate) struct ParamDrag { owner: Entity, name: String, start: f32, original: Param }

impl ParamDrag {
    pub(crate) fn begin(state: &EditorState, app: &App, id: &str, x: f32) -> Option<Self> {
        if state.is_playing { return None; }
        let owner = state.inspected_entity()?;
        let name = id.strip_prefix("Input_LocParamVal_")?;
        let original = app.world.get::<Binding>(owner)?.params.get(name)?.clone();
        (!matches!(original, Param::Text(_))).then(|| Self { owner, name: name.into(), start: x, original })
    }

    pub(crate) fn update(&self, app: &mut App, x: f32) {
        let delta = x - self.start;
        let value = if delta.abs() < 3.0 { self.original.clone() } else { match self.original {
            Param::Int(value) => Param::Int(value.saturating_add((delta / 3.0).round() as i64)),
            Param::Float { value, precision } => Param::Float { value: value + f64::from(delta) / 10.0, precision },
            Param::Text(_) => return,
        } };
        let changed = if let Some(mut binding) = app.world.get_mut::<Binding>(self.owner) && let Some(current) = binding.params.get_mut(&self.name) && *current != value {
            *current = value;
            true
        } else { false };
        if changed { refresh(app); }
    }

    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, x: Option<f32>) {
        if let Some(x) = x { self.update(app, x); }
        let Some(binding) = app.world.get::<Binding>(self.owner).cloned() else { return; };
        if let Some(mut current) = app.world.get_mut::<Binding>(self.owner) { current.params.insert(self.name.clone(), self.original); }
        if let Some(x) = x {
            if (x - self.start).abs() < 3.0 { command(&format!("Input_LocParamVal_{}", self.name), state, app); }
            else { apply_binding(state, app, self.owner, "Scrub UI Text Localization Param", Some(binding)); }
        } else { refresh(app); }
    }
}

pub(crate) fn is_table(path: &Path) -> bool { string_table::is_string_table(&path.to_string_lossy()) }

pub(crate) fn table_stem(name: &str) -> &str {
    if string_table::is_string_table(name) { &name[..name.len() - string_table::STRING_TABLE_SUFFIX.len()] } else { name }
}

pub(crate) fn catalog(world: &World) -> Option<&Catalog> { world.get_resource::<LocalizationRuntime>().map(|runtime| runtime.catalog.as_ref()) }

pub(crate) fn locale(world: &World) -> &str { world.get_resource::<LocalizationRuntime>().map_or("en-US", LocalizationRuntime::active_locale) }

pub(crate) fn refresh(app: &mut App) { me_ui_bridge::canvas_localization::refresh(&mut app.world); }

pub(crate) fn reload_authored_catalog(app: &mut App) { me_ui_bridge::canvas_localization::reload_authored_catalog(&mut app.world); }

pub(crate) fn field_value<'a>(state: &'a EditorState, id: &str, value: &'a str) -> (&'a str, bool) {
    state.localization_authoring.field.as_ref().filter(|field| field.id == id).map_or((value, false), |field| (&field.value, true))
}

pub(crate) fn translation_field(state: &EditorState) -> Option<(u64, &str, &str)> {
    let field = state.localization_authoring.field.as_ref()?;
    let (entry, locale) = field.id.strip_prefix("LocEntryValueInput_")?.split_once('_')?;
    Some((entry.parse().ok()?, locale, &field.value))
}

pub(crate) fn plural_field(state: &EditorState) -> Option<(u64, &str, &str, &str)> {
    let field = state.localization_authoring.field.as_ref()?;
    let rest = field.id.strip_prefix("LocEntryPluralInput_")?;
    let (entry, locale_and_cat) = rest.split_once('_')?;
    let (locale, category) = locale_and_cat.rsplit_once('_')?;
    Some((entry.parse().ok()?, locale, category, &field.value))
}

pub(crate) fn close_picker(state: &mut EditorState) {
    if state.localization_authoring.picker.take().is_some() && state.localization_authoring.field.as_ref().is_some_and(|f| f.id == "LocKeyPickerSearchInput") {
        state.localization_authoring.field = None;
        state.ime_preedit.clear();
    }
}

pub(crate) fn focus_field(state: &mut EditorState, id: &str, value: String) {
    state.localization_authoring.field = Some(Field { id: id.into(), original: value.clone(), value, replace: false, owner: state.inspected_entity() });
    state.ime_preedit.clear();
}

pub(crate) fn select_field(state: &mut EditorState, id: &str, value: String) {
    focus_field(state, id, value);
    if let Some(field) = &mut state.localization_authoring.field { field.replace = true; }
}

pub(crate) fn insert_text(state: &mut EditorState, text: &str) -> bool {
    let Some(field) = &mut state.localization_authoring.field else { return false; };
    if std::mem::take(&mut field.replace) { field.value.clear(); }
    field.value.push_str(text);
    if field.id == "LocKeyPickerSearchInput" && let Some(picker) = &mut state.localization_authoring.picker { picker.index = 0; }
    true
}

pub(crate) fn finish_field(state: &mut EditorState, app: &mut App) -> bool {
    let Some(field) = state.localization_authoring.field.take() else { return false; };
    state.ime_preedit.clear();
    if field.id == "LocKeyPickerSearchInput" {
        if let Some(picker) = &mut state.localization_authoring.picker { picker.query = field.value; picker.index = 0; }
    } else if field.id == "Input_ProjLocAddTag" || field.id.starts_with("Input_ProjLocChain_") {
        settings::field(&field.id, &field.value, state, app);
    } else if let Some(owner) = field.owner.filter(|&owner| state.inspected_entity() == Some(owner))
        && (field.id.starts_with("Input_LocParamVal_") || field.id.starts_with("Input_LocParamPrec_") || field.id == "Input_LocParamNewName") {
        if field.value != field.original { param_field(state, app, owner, &field.id, &field.value); }
    } else if field.value != field.original { tables::field(&field.id, &field.value, state); }
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text: Option<&str>, ctrl: bool, shift: bool, alt: bool) -> bool {
    if code == Some(KeyCode::Escape) && tables::stay(state) { return true; }
    if !alt && ctrl && matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) {
        let redo = shift || code == Some(KeyCode::KeyY);
        if settings::active(state) { return settings::command(if redo { "ProjLocRedoBtn" } else { "ProjLocUndoBtn" }, state, app); }
        if tables::active(state) { return tables::command(if redo { "LocTableRedoBtn" } else { "LocTableUndoBtn" }, state, app); }
    }
    if !ctrl && !alt && state.localization_authoring.picker.is_some() {
        if code == Some(KeyCode::Escape) { state.localization_authoring.field = None; state.ime_preedit.clear(); state.close_menus(); return true; }
        if matches!(code, Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Enter | KeyCode::NumpadEnter)) {
            ui::picker_key(state, app, code.unwrap());
            return true;
        }
    }
    let Some(field) = &mut state.localization_authoring.field else { return false; };
    match code {
        Some(KeyCode::Escape) => { state.localization_authoring.field = None; state.ime_preedit.clear(); }
        Some(KeyCode::Tab) if !shift && field.id.starts_with("LocEntryKeyInput_") => {
            let entry_id = field.id.trim_start_matches("LocEntryKeyInput_");
            let default = catalog(&app.world).map_or("en-US", |catalog| catalog.settings.default_locale.as_str());
            let target = format!("LocEntryValueInput_{entry_id}_{default}");
            finish_field(state, app);
            tables::command(&target, state, app);
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab) => { finish_field(state, app); }
        Some(KeyCode::KeyA) if ctrl => field.replace = true,
        Some(KeyCode::Backspace) if !ctrl && !alt => if std::mem::take(&mut field.replace) { field.value.clear(); } else { field.value.pop(); },
        _ if !ctrl && !alt => if let Some(text) = text { insert_text(state, text); },
        _ => return false,
    }
    true
}

pub(crate) fn apply_binding(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, value: Option<Binding>) {
    if state.is_playing || app.world.get::<Binding>(entity) == value.as_ref() { return; }
    crate::canvas_ops::edit_components(state, app, entity, label, [Edit::LocalizedText(value)]);
    refresh(app);
}

fn edit_binding(state: &mut EditorState, app: &mut App, owner: Entity, label: &str, edit: impl FnOnce(&mut Binding)) {
    let mut value = app.world.get::<Binding>(owner).cloned().unwrap_or_default();
    edit(&mut value);
    apply_binding(state, app, owner, label, Some(value));
}

pub(crate) fn apply_dropdown(state: &mut EditorState, app: &mut App, owner: Entity, index: usize, key: String) {
    if crate::inspector_standard_control_actions::set_localization(state, app, owner, index, &key) { refresh(app); }
}

pub(crate) fn select_entry(state: &mut EditorState, app: &mut App, owner: Entity, option: Option<usize>, table: Option<StringTableRef>, entry_id: u64, key: String) {
    if let Some(index) = option { apply_dropdown(state, app, owner, index, key); }
    else { edit_binding(state, app, owner, "Bind UI Text Localization Entry", |binding| { binding.enabled = true; binding.table = table; binding.entry_id = Some(entry_id); binding.key = key; }); }
    state.localization_authoring.picker = None;
    state.localization_authoring.field = None;
}

pub(crate) fn open_table(state: &mut EditorState, source: &StringTableSource, entry: Option<u64>) -> bool {
    let path = state.project_root.join(&source.path);
    if state.selected_asset.as_ref().is_some_and(|current| {
        current != &path && crate::asset_db::trash::dirty_under(state, current)
    }) {
        state.status_message = "Apply or revert the edited asset before locating a String Table.".into();
        return false;
    }
    // The runtime catalog may predate an external replacement or a Project refresh.
    if !path.starts_with(&state.assets_root)
        || me_project::relative_path(Path::new(&source.path)).is_err()
        || !path.is_file()
        || !AssetMeta::read(&path, &source.path, ImporterKind::StringTable)
            .is_ok_and(|meta| meta.guid == source.guid && meta.importer == ImporterKind::StringTable)
    {
        state.status_message = "String Table changed or is missing. Refresh the localization catalog.".into();
        return false;
    }
    crate::tile_palette::ping_path(state, path.clone());
    let cursor = crate::project_panel::rows::Cursor::Asset(path);
    crate::project_panel::selection::single(state, cursor.clone());
    state.project_keyboard_cursor = Some(cursor);
    state.localization_authoring.table.borrow_mut().reveal = entry;
    state.insp_scroll = 0.0;
    if state.inspector_locked { state.log("INFO", "Unlock Inspector to show the String Table"); }
    true
}

#[test]
fn localization_ping_reveals_the_catalog_file_and_rejects_replacement() {
    use crate::project_panel::{rows::Cursor, selection};
    use std::fs;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/localization-ping");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let root = stage.path().join("assets");
    let nested = root.join("Languages/UI");
    fs::create_dir_all(&nested).unwrap();
    let relative = format!("assets/Languages/UI/Menu{}", string_table::STRING_TABLE_SUFFIX);
    let path = stage.path().join(&relative);
    let table = StringTableAsset::new("Menu".into());
    fs::write(&path, ron::ser::to_string(&table).unwrap()).unwrap();
    let meta = AssetMeta::for_path(&relative, ImporterKind::StringTable);
    meta.write(&path).unwrap();
    let source = StringTableSource { guid: meta.guid, path: relative, table };
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    state.project_search = "unrelated search".into();
    state.project_favorite = Some(crate::state::AssetFavorite::AllModels);
    state.project_sprite_slice = 5;
    assert!(open_table(&mut state, &source, Some(42)));
    assert_eq!(state.current_dir, nested);
    assert!(state.project_search.is_empty() && state.project_favorite.is_none());
    assert_eq!(state.disk_entries.len(), 1);
    assert_eq!(state.disk_entries[0].path, path);
    assert_eq!(state.project_sprite_slice, 0);
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(path.clone())));
    assert_eq!(selection::count(&state), 1);
    assert_eq!(state.tile_palette.project_reveal(), Some(path.clone()));
    assert_eq!(state.localization_authoring.table.borrow().reveal, Some(42));
    state.open_folder(root.clone());
    state.project_search = "keep".into();
    AssetMeta::for_path("different", ImporterKind::StringTable).write(&path).unwrap();
    assert!(!open_table(&mut state, &source, Some(84)));
    assert_eq!(state.current_dir, root);
    assert_eq!(state.project_search, "keep");
    assert_eq!(state.localization_authoring.table.borrow().reveal, Some(42));
}

fn create_table(state: &mut EditorState) -> Result<(), String> {
    let folder = &state.current_dir;
    let (name, path) = (0..).map(|index| {
        let name = if index == 0 { "NewStringTable".to_owned() } else { format!("NewStringTable {index}") };
        let path = folder.join(format!("{name}{}", string_table::STRING_TABLE_SUFFIX));
        (name, path)
    }).find(|(_, path)| !path.exists() && !AssetMeta::sidecar_path(path).exists()).unwrap();
    let asset = StringTableAsset::new(name);
    let content = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default()).map_err(|error| error.to_string())?;
    crate::asset_db::creation::create(state, &path, content.as_bytes(), ImporterKind::StringTable).map_err(|error| error.to_string())?;
    state.refresh_assets();
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path);
    state.begin_rename_selected_asset();
    Ok(())
}

pub(crate) fn create_and_bind(state: &mut EditorState, app: &mut App, owner: Entity, key: &str) -> Result<(), String> {
    if state.is_playing || !string_table::valid_entry_key(key) { return Err("InvalidEntryKey".into()); }
    let catalog = catalog(&app.world).ok_or("Localization unavailable")?;
    let source = app.world.get::<Binding>(owner).and_then(|binding| binding.table.as_ref())
        .or(catalog.settings.tables.first()).and_then(|reference| catalog.tables.resolve(reference)).ok_or("Choose a target String Table first")?;
    let path = state.project_root.join(&source.path);
    let mut asset = string_table::StringTableIndex::read(&source.path, &path).map_err(|error| error.to_string())?.table;
    if asset.entries.iter().any(|entry| entry.key == key) { return Err("DuplicateEntryKey".into()); }
    let entry = asset.add_entry().map_err(|error| error.to_string())?;
    entry.key = key.into();
    let literal = app.world.get::<UiText>(owner).map_or("", |text| text.text.as_str());
    entry.translations.insert(catalog.settings.default_locale.clone(), literal.replace('{', "{{").replace('}', "}}"));
    let id = entry.entry_id;
    let reference = source.reference();
    asset.save(&path).map_err(|error| error.to_string())?;
    reload_authored_catalog(app);
    select_entry(state, app, owner, None, Some(reference), id, key.into());
    Ok(())
}

fn param_field(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, text: &str) {
    if id == "Input_LocParamNewName" {
        if !string_table::valid_param_name(text) { state.log("WARN", "Invalid localization parameter name"); return; }
        edit_binding(state, app, owner, "Add UI Text Localization Param", |binding| { binding.params.entry(text.into()).or_insert_with(|| Param::Text(String::new())); });
        return;
    }
    if let Some(name) = id.strip_prefix("Input_LocParamPrec_") {
        let Ok(precision @ 0..=6) = text.parse::<u8>() else { state.log("WARN", "Localization precision must be 0–6"); return; };
        edit_binding(state, app, owner, "Edit UI Text Localization Param", |binding| {
            if let Some(Param::Float { precision: value, .. }) = binding.params.get_mut(name) { *value = precision; }
        });
        return;
    }
    let Some(name) = id.strip_prefix("Input_LocParamVal_") else { return; };
    let current = app.world.get::<Binding>(owner).and_then(|binding| binding.params.get(name));
    let value = match current {
        Some(Param::Int(_)) => text.parse().ok().map(Param::Int),
        Some(Param::Float { precision, .. }) => text.parse::<f64>().ok().filter(|value| value.is_finite()).map(|value| Param::Float { value: if value == 0.0 { 0.0 } else { value }, precision: *precision }),
        _ => Some(Param::Text(text.into())),
    };
    if let Some(value) = value { edit_binding(state, app, owner, "Edit UI Text Localization Param", |binding| { binding.params.insert(name.into(), value); }); }
    else { state.log("WARN", "Invalid localization parameter value"); }
}

pub(crate) fn param_type(state: &mut EditorState, app: &mut App, owner: Entity, name: &str, kind: usize) {
    edit_binding(state, app, owner, "Edit UI Text Localization Param Type", |binding| {
        let Some(value) = binding.params.get_mut(name) else { return; };
        *value = match (&*value, kind) {
            (Param::Text(_), 0) | (Param::Int(_), 1) | (Param::Float { .. }, 2) => return,
            (Param::Float { value, .. }, 0) => Param::Text(value.to_string()),
            (value, 0) => Param::Text(ui::param_text(value)),
            (Param::Float { value, .. }, 1) => Param::Int(*value as i64),
            (Param::Text(text), 1) => Param::Int(text.parse().unwrap_or(0)),
            (Param::Int(value), 2) => Param::Float { value: *value as f64, precision: 0 },
            (Param::Text(text), 2) => Param::Float { value: text.parse::<f64>().ok().filter(|value| value.is_finite()).unwrap_or(0.0), precision: 2 },
            _ => return,
        };
    });
}

fn select_entity(state: &mut EditorState, app: &App, entity: Entity) {
    state.select_entity(Some(entity), app);
    state.focus_panel = FocusPanel::Hierarchy;
    state.insp_scroll = 0.0;
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if settings::command(id, state, app) || tables::command(id, state, app) || ui::picker_command(id, state, app) { return true; }
    if id == "Menu_CreateStringTable" {
        if !state.is_playing {
            match create_table(state) {
                Ok(()) => reload_authored_catalog(app),
                Err(error) => state.log("ERR", error),
            }
        }
        return true;
    }
    let Some(owner) = state.inspected_entity() else { return false; };
    let Some(binding) = app.world.get::<Binding>(owner).cloned().or_else(|| app.world.get::<UiText>(owner).map(|_| Binding::default())) else {
        return match id {
            "Btn_InputSelectPlaceholder" => { if let Ok(target) = CanvasBindingSlot::InputPlaceholder.resolve(&app.world, owner) { select_entity(state, app, target); } true }
            "Btn_InputMoveLocToPlaceholder" if !state.is_playing => { move_input_binding(state, app, owner); true }
            _ => false,
        };
    };
    match id {
        "Fold_UiTextAuthorLiteral" => state.localization_authoring.literal_open = !state.localization_authoring.literal_open,
        "Btn_UiTextLocateLocEntry" | "Btn_UiTextPingLocTable" | "Btn_LocTraceOpenEntry" | "Btn_LocTraceFillLocale" | "Btn_LocOpenTargetTable" => {
            if let Some((source, entry)) = catalog(&app.world).and_then(|catalog| catalog.entry(binding.table.as_ref(), binding.entry_id, &binding.key)) {
                let locate = matches!(id, "Btn_UiTextLocateLocEntry" | "Btn_LocTraceOpenEntry" | "Btn_LocTraceFillLocale");
                if !open_table(state, source, locate.then_some(entry.entry_id)) { return true; }
                if id == "Btn_LocTraceFillLocale" {
                    let locale = locale(&app.world);
                    state.localization_authoring.table.borrow_mut().edit_locale(source, locale);
                    focus_field(state, &format!("LocEntryValueInput_{}_{locale}", entry.entry_id), entry.translations.get(locale).cloned().unwrap_or_default());
                }
            } else if let Some(source) = catalog(&app.world).and_then(|catalog| catalog.tables.resolve(binding.table.as_ref().or(catalog.settings.tables.first())?)) { open_table(state, source, None); }
        }
        "Btn_LocTraceOpenSettings" => settings::open(state),
        _ if state.is_playing => return false,
        "Chk_UiTextLocalize" => edit_binding(state, app, owner, "Toggle UI Text Localization", |value| value.enabled = !value.enabled),
        "Btn_LocUseAutoTables" => edit_binding(state, app, owner, "Use Project String Tables", |value| { value.table = None; value.entry_id = None; }),
        "Btn_UiTextLocClear" => apply_binding(state, app, owner, "Clear UI Text Localization", None),
        "Btn_LocCreateMissingEntry" => if let Err(error) = create_and_bind(state, app, owner, &binding.key) { state.log("ERR", error); },
        "Btn_LocParamFillAll" => {
            let missing = ui::resolution(&app.world, owner).map_or_else(Default::default, |result| result.missing_params);
            edit_binding(state, app, owner, "Bind Missing Localization Params", |binding| for name in missing { binding.params.entry(name).or_insert_with(|| Param::Text(String::new())); });
        }
        "Btn_LocParamAddCustom" | "Input_LocParamNewName" => focus_field(state, "Input_LocParamNewName", String::new()),
        _ => {
            if let Some(name) = id.strip_prefix("Input_LocParamVal_") { select_field(state, id, binding.params.get(name).map_or_else(String::new, |value| match value { Param::Float { value, .. } => value.to_string(), _ => ui::param_text(value) })); }
            else if let Some(name) = id.strip_prefix("Input_LocParamPrec_") { if let Some(Param::Float { precision, .. }) = binding.params.get(name) { select_field(state, id, precision.to_string()); } }
            else if let Some(name) = id.strip_prefix("Btn_LocParamBind_") {
                edit_binding(state, app, owner, "Add UI Text Localization Param", |binding| { binding.params.entry(name.into()).or_insert_with(|| Param::Text(String::new())); });
                focus_field(state, &format!("Input_LocParamVal_{name}"), String::new());
            }
            else if let Some(name) = id.strip_prefix("Btn_LocParamDel_") { edit_binding(state, app, owner, "Remove UI Text Localization Param", |binding| { binding.params.remove(name); }); }
            else { return false; }
        }
    }
    true
}

fn move_input_binding(state: &mut EditorState, app: &mut App, owner: Entity) {
    if app.world.get::<UiInputField>(owner).is_none() { return; }
    let (Ok(text), Ok(placeholder)) = (CanvasBindingSlot::InputText.resolve(&app.world, owner), CanvasBindingSlot::InputPlaceholder.resolve(&app.world, owner)) else { return; };
    if text == placeholder { return; }
    let Some(value) = app.world.get::<Binding>(text).cloned() else { return; };
    let ops = vec![crate::canvas_ops::edit_op(text, Edit::LocalizedText(None)), crate::canvas_ops::edit_op(placeholder, Edit::LocalizedText(Some(value)))];
    state.commit_tx(app, TransactionBatch { label: "Move Localization to Placeholder".into(), ops });
    refresh(app);
}
