use super::{App, EditorState, Inspector, Table, UiNodeId, UiTree, actions, csv, edited_table, kit, pk, table_locales, ui};
use me_asset::{AssetMeta, ImporterKind, meta::ASSET_META_SCHEMA_VERSION};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

#[path = "localization_table_ui_xliff_codec.rs"]
mod codec;

const IMPORT: &str = "LocTableImportXliffBtn";
const EXPORT: &str = "LocTableExportXliffBtn";
const SOURCE: &str = "LocTableXliffSourceBtn";
const TARGET: &str = "LocTableXliffTargetBtn";

#[derive(Default)]
pub(super) struct Languages { source: Option<String>, target: Option<String> }

impl Languages {
    fn pair<'a>(&self, locales: &[&'a str], default: &'a str, preferred: &str) -> (&'a str, Option<&'a str>) {
        let source = locales.iter().copied().find(|tag| Some(*tag) == self.source.as_deref()).unwrap_or(default);
        let mut targets = locales.iter().copied().filter(|tag| *tag != source);
        let target = targets.clone().find(|tag| Some(*tag) == self.target.as_deref())
            .or_else(|| targets.clone().find(|tag| *tag == preferred)).or_else(|| targets.next());
        (source, target)
    }
}

fn default_language(app: &App) -> &str {
    actions::catalog(&app.world).map_or("en-US", |catalog| catalog.settings.default_locale.as_str())
}

fn preferred_language<'a>(app: &'a App, inspector: &'a Inspector) -> &'a str {
    inspector.locale.as_deref().unwrap_or_else(|| actions::locale(&app.world))
}

pub(super) fn toolbar(tree: &mut UiTree, app: &App, state: &EditorState, inspector: &Inspector, parent: UiNodeId, table: &Table, valid: bool) {
    let supported = cfg!(windows) || me_platform::dialog::SUPPORTED;
    let locales = table_locales(app, table);
    let (source, target) = inspector.xliff.pair(&locales, default_language(app), preferred_language(app, inspector));
    let languages = kit::row(tree, "LocTableXliffLanguages", 23.0, 4.0, [0.0; 2]);
    tree.add_child(parent, languages);
    ui::button(tree, state, languages, SOURCE, &format!("Source · {source}"), pk::TEXT, supported && locales.len() > 1);
    ui::button(tree, state, languages, TARGET, &format!("Target · {}", target.unwrap_or("None")), pk::TEXT, supported && locales.len() > 2);
    let controls = kit::row(tree, "LocTableXliffToolbar", 23.0, 4.0, [0.0; 2]);
    tree.add_child(parent, controls);
    ui::button(tree, state, controls, IMPORT, "Import XLIFF", pk::TEXT, supported && valid && target.is_some() && !state.is_playing);
    ui::button(tree, state, controls, EXPORT, "Export XLIFF", pk::TEXT, supported && valid && target.is_some());
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action { Import, Export }

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    command_with_picker(id, state, app, |action| {
        let title = if action == Action::Import { "Import XLIFF 1.2" } else { "Export XLIFF 1.2" };
        csv::choose_file(action == Action::Import, title, csv::FileFormat::Xliff, "string-table.xlf")
    })
}

enum Outcome { Unchanged(String), Imported(Table, String), Exported(String) }

fn command_with_picker(id: &str, state: &mut EditorState, app: &mut App, choose: impl FnOnce(Action) -> Result<Option<PathBuf>, String>) -> bool {
    let action = match id {
        IMPORT => Action::Import,
        EXPORT => Action::Export,
        SOURCE | TARGET => { cycle(id, state, app); return true; }
        _ => return false,
    };
    if action == Action::Import && state.is_playing { return true; }
    let result = (|| -> Result<Option<Outcome>, String> {
        let inspector = state.localization_authoring.table.borrow();
        if state.selected_asset.as_deref() != Some(inspector.path.as_path()) { return Ok(None); }
        let Some(draft) = &inspector.draft else { return Ok(None); };
        let table = edited_table(state, &draft.author);
        table.clone().normalized().map_err(|error| error.to_string())?;
        let locales = table_locales(app, &table);
        let (source, target) = inspector.xliff.pair(&locales, default_language(app), preferred_language(app, &inspector));
        let target = target.ok_or("Add another language to the Localization settings to use XLIFF.")?;
        let Some(path) = choose(action)? else { return Ok(None); };
        let original = original(&inspector.path)?;
        if action == Action::Import {
            let mut bytes = Vec::new();
            File::open(&path).and_then(|file| file.take(codec::MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
                .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
            let imported = codec::import(&table, &bytes, &original, source, target)?;
            if imported == table { return Ok(Some(Outcome::Unchanged("XLIFF matches the current draft.".into()))); }
            return Ok(Some(Outcome::Imported(imported, target.into())));
        }
        if !path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("xlf") || ext.eq_ignore_ascii_case("xliff")) {
            return Err("Choose a .xlf or .xliff destination.".into());
        }
        let xml = codec::export(&table, &original, source, target)?;
        save(&path, xml.as_bytes()).map_err(|error| format!("Could not write {}: {error}", path.display()))?;
        Ok(Some(Outcome::Exported(format!("Saved {}", path.display()))))
    })();
    match result {
        Ok(None) => {}
        Ok(Some(Outcome::Unchanged(status) | Outcome::Exported(status))) => {
            state.localization_authoring.table.get_mut().error = None;
            state.status_message = status;
        }
        Ok(Some(Outcome::Imported(imported, target))) => {
            actions::finish_field(state, app);
            let inspector = state.localization_authoring.table.get_mut();
            if let Some(draft) = &mut inspector.draft { draft.edit(|table| *table = imported); }
            inspector.locale = Some(target);
            inspector.error = None;
            inspector.reveal = None;
            inspector.page = 0;
            state.insp_scroll = 0.0;
            state.status_message = "Imported XLIFF into the draft. Apply to save changes.".into();
        }
        Err(error) => {
            state.localization_authoring.table.get_mut().error = Some(error.clone());
            state.status_message = error.clone();
            state.log("ERR", error);
        }
    }
    true
}

fn cycle(id: &str, state: &mut EditorState, app: &App) {
    let inspector = state.localization_authoring.table.get_mut();
    if state.selected_asset.as_deref() != Some(inspector.path.as_path()) { return; }
    let Some(draft) = &inspector.draft else { return; };
    let locales = table_locales(app, &draft.author);
    let (source, target) = inspector.xliff.pair(&locales, default_language(app), preferred_language(app, inspector));
    if id == SOURCE {
        inspector.xliff.source = next(&locales, Some(source));
    } else {
        let targets: Vec<_> = locales.into_iter().filter(|tag| *tag != source).collect();
        inspector.xliff.target = next(&targets, target);
    }
}

fn next(locales: &[&str], current: Option<&str>) -> Option<String> {
    let index = locales.iter().position(|tag| Some(*tag) == current).map_or(0, |index| index + 1);
    locales.get(index).or_else(|| locales.first()).map(|tag| (*tag).into())
}

fn original(path: &Path) -> Result<String, String> {
    let sidecar = AssetMeta::sidecar_path(path);
    let bytes = fs::read(&sidecar).map_err(|error| format!("Could not read {}: {error}", sidecar.display()))?;
    let meta = AssetMeta::parse_bytes(&bytes).map_err(|error| error.to_string())?;
    if meta.schema_version != ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::StringTable || meta.guid.is_zero() {
        return Err("Invalid String Table sidecar identity.".into());
    }
    Ok(format!("urn:uuid:{}", meta.guid))
}

fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let nonce = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(".string-table-xliff-{}-{nonce}.tmp", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let finished = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = finished.and_then(|_| fs::rename(&temporary, path));
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

#[cfg(test)]
#[path = "localization_table_ui_xliff_tests.rs"]
mod tests;
