mod input;
mod view;
#[cfg(test)]
mod tests;

pub(crate) use input::{active, cancel, command, ime_anchor, ime_owner, key, pointer, route_ime, text};
pub(crate) use view::build;

use crate::state::EditorState;
use me_asset::project_data::{MAX_BYTES, typed::{self, DataAsset, DataKind, MAX_FIELDS}};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ui::text_edit::TextEdit;
use serde_json::Value;
use std::{cell::{Cell, RefCell}, collections::BTreeMap, io::Read, path::{Path, PathBuf}, rc::Rc};

const TYPES: [(DataKind, &str); 4] = [
    (DataKind::Bool, "bool"), (DataKind::I32, "i32"), (DataKind::F32, "f32"), (DataKind::String, "string"),
];

#[derive(Default)]
pub(crate) struct Authoring {
    cached: RefCell<Option<Cached>>,
    drafts: BTreeMap<PathBuf, Draft>,
    focus: Option<Focus>,
    focus_serial: u64,
    kind_menu: Option<(PathBuf, usize)>,
    reload: Option<PathBuf>,
    notice: Option<(PathBuf, String, bool)>,
}

struct Cached {
    path: PathBuf,
    index_revision: u64,
    result: Result<Rc<Revision>, String>,
}

struct Revision {
    path: PathBuf,
    guid: AssetGuid,
    source: Vec<u8>,
    meta: Vec<u8>,
    form: Form,
}

struct Draft {
    base: Rc<Revision>,
    form: Form,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Form {
    schema: String,
    fields: Vec<Field>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Field {
    name: String,
    kind: DataKind,
    value: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Target { Schema, Name(usize), Value(usize) }

struct Focus {
    path: PathBuf,
    target: Target,
    serial: u64,
    original: String,
    edit: TextEdit,
    scroll: Cell<f32>,
}

impl Focus {
    fn line_id(&self) -> String { format!("DataAssetCaret_{}", self.serial) }
}

impl Target {
    fn id(self) -> String {
        match self {
            Self::Schema => "DataAssetSchema".into(),
            Self::Name(index) => format!("DataAssetFieldName_{index}"),
            Self::Value(index) => format!("DataAssetFieldValue_{index}"),
        }
    }

    fn get(self, form: &Form) -> Option<&String> {
        match self {
            Self::Schema => Some(&form.schema),
            Self::Name(index) => form.fields.get(index).map(|field| &field.name),
            Self::Value(index) => form.fields.get(index).filter(|field| field.kind != DataKind::Bool).map(|field| &field.value),
        }
    }

    fn edit(self, form: &mut Form) -> Option<&mut String> {
        match self {
            Self::Schema => Some(&mut form.schema),
            Self::Name(index) => form.fields.get_mut(index).map(|field| &mut field.name),
            Self::Value(index) => form.fields.get_mut(index).filter(|field| field.kind != DataKind::Bool).map(|field| &mut field.value),
        }
    }
}

impl Form {
    fn from_asset(asset: &DataAsset) -> Self {
        let fields = asset.fields.iter().map(|(name, kind)| {
            let value = &asset.values[name];
            let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            Field { name: name.clone(), kind: *kind, value }
        }).collect();
        Self { schema: asset.schema.clone(), fields }
    }

    fn asset(&self) -> Result<DataAsset, String> {
        let mut asset = DataAsset { version: 1, schema: self.schema.clone(), fields: BTreeMap::new(), values: BTreeMap::new() };
        for field in &self.fields {
            let value = match field.kind {
                DataKind::Bool => field.value.parse::<bool>().ok().map(Value::from),
                DataKind::I32 => field.value.trim().parse::<i32>().ok().map(Value::from),
                DataKind::F32 => field.value.trim().parse::<f64>().ok().filter(|value| (*value as f32).is_finite())
                    .and_then(serde_json::Number::from_f64).map(Value::Number),
                DataKind::String => Some(Value::String(field.value.clone())),
            }.ok_or_else(|| format!("Enter a valid value for {}.", field.name))?;
            if asset.fields.insert(field.name.clone(), field.kind).is_some() {
                return Err(format!("Field name '{}' is duplicated.", field.name));
            }
            asset.values.insert(field.name.clone(), value);
        }
        asset.validate()?;
        Ok(asset)
    }

    fn add(&mut self) {
        if self.fields.len() >= MAX_FIELDS { return; }
        if let Some(name) = (1..=MAX_FIELDS).map(|index| format!("field{index}"))
            .find(|name| self.fields.iter().all(|field| &field.name != name)) {
            self.fields.push(Field { name, kind: DataKind::Bool, value: "false".into() });
        }
    }
}

pub(crate) fn is_asset(state: &EditorState, path: &Path) -> bool {
    path.starts_with(&state.assets_root) && relative(&state.project_root, path).is_ok()
}

pub(crate) fn dirty_under(state: &EditorState, target: &Path) -> bool {
    state.script_ui.data_asset.drafts.iter().any(|(path, draft)| path.starts_with(target) && draft.form != draft.base.form)
}

fn relative(root: &Path, path: &Path) -> Result<String, String> {
    let relative = path.strip_prefix(root).map_err(|_| "Data asset is outside the project.")?
        .to_str().ok_or("Data asset path is not UTF-8.")?.replace('\\', "/");
    if !typed::is_typed_path(&relative) { return Err("Expected a registered assets/Data/*.data.json path.".into()); }
    Ok(relative)
}

fn selected(state: &EditorState) -> Option<&Path> {
    crate::inspector_panel::asset_lock::selected_preview(state).filter(|path| {
        is_asset(state, path) && !state.multi_selected() && !crate::project_panel::selection::has_foreign_target(state)
            && state.audio.deferred.is_none()
    })
}

fn owner_marker(state: &EditorState, path: &Path) -> String { format!("DataAssetOwner::{}", state.rel_path(path)) }

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let file = me_project::open_plain_single_link_file(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() > MAX_BYTES { return Err(format!("{} exceeds 1 MiB.", path.display())); }
    Ok(bytes)
}

fn revision_path(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let relative = relative(root, path)?;
    Ok(std::path::absolute(root).map_err(|error| error.to_string())?.join(relative))
}

fn read_revision(root: &Path, path: &Path) -> Result<Rc<Revision>, String> {
    let absolute = revision_path(root, path)?;
    let meta = read(&AssetMeta::sidecar_path(&absolute))?;
    let header = AssetMeta::parse_bytes(&meta).map_err(|error| format!("Invalid Data asset metadata: {error}"))?;
    if header.guid.is_zero() || header.importer != ImporterKind::Raw
        || !(1..=me_asset::meta::ASSET_META_SCHEMA_VERSION).contains(&header.schema_version) {
        return Err("Data asset requires a Raw .meta with a supported version and a valid GUID.".into());
    }
    let source = read(&absolute)?;
    let form = Form::from_asset(&DataAsset::parse(&source)?);
    Ok(Rc::new(Revision { path: path.into(), guid: header.guid, source, meta, form }))
}

fn current(state: &EditorState, path: &Path) -> Result<Rc<Revision>, String> {
    let cache = &state.script_ui.data_asset.cached;
    let index_revision = state.asset_index_revision;
    if let Some(entry) = &*cache.borrow() && entry.path == path && entry.index_revision == index_revision {
        return entry.result.clone();
    }
    let result = read_revision(&state.project_root, path);
    cache.replace(Some(Cached { path: path.into(), index_revision, result: result.clone() }));
    result
}

fn same_revision(first: &Revision, second: &Revision) -> bool {
    first.path == second.path && first.guid == second.guid && first.source == second.source && first.meta == second.meta
}

fn publish(root: &Path, base: &Revision, next: &DataAsset) -> Result<Rc<Revision>, String> {
    let absolute = revision_path(root, &base.path)?;
    let relative = relative(root, &base.path)?;
    let parent = absolute.parent().ok_or("Invalid Data asset directory.")?;
    let bytes = next.encode()?;
    let root_absolute = std::path::absolute(root).map_err(|error| error.to_string())?;
    let directories: Vec<_> = parent.ancestors().take_while(|path| path.starts_with(&root_absolute)).collect();
    let _pins = directories.into_iter().rev().map(me_project::pin_plain_directory)
        .collect::<std::io::Result<Vec<_>>>().map_err(|error| error.to_string())?;
    me_project::atomic_bytes_checked(&absolute, parent, &bytes, true, || {
        let unchanged = || -> Result<(), String> {
            let current = read_revision(root, &base.path)?;
            if !same_revision(base, &current) { return Err("Data asset or .meta changed externally. Reload before saving.".into()); }
            Ok(())
        };
        unchanged().map_err(|error| me_project::ProjectError::at("RevisionConflict", &absolute, error))?;
        typed::validate_edit(root, &relative, base.guid, next)
            .map_err(|error| me_project::ProjectError::at("InvalidDataAsset", &absolute, error))?;
        unchanged().map_err(|error| me_project::ProjectError::at("RevisionConflict", &absolute, error))
    }).map_err(|error| error.to_string())?;
    Ok(Rc::new(Revision { path: base.path.clone(), guid: base.guid, source: bytes, meta: base.meta.clone(), form: Form::from_asset(next) }))
}
