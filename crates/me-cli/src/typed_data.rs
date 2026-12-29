use crate::web_manifest::slash;
use me_asset::ScriptAssetIndex;
use me_platform::vfs::{OsDirectoryMount, Vfs};
use me_project::{ProjectError, contained_file, relative_path};
use me_scene::SceneAsset;
use me_script::{LoadedScriptModule, ScriptAssetSources, ScriptError, ScriptFaultKind, ScriptFieldSchema, ScriptFieldValue,
    ScriptSchemaCache, ScriptSourceLoader, VfsScriptSourceLoader};
use std::{cell::OnceCell, collections::HashMap, path::{Path, PathBuf}, sync::Arc};

pub(crate) struct TypedDataBindings<'a> {
    project: &'a Path,
    scripts: OnceCell<Result<ScriptAssetIndex, me_asset::AssetError>>,
    loader: Arc<BehaviourSchemaLoader>,
    cache: ScriptSchemaCache,
    schemas: HashMap<String, Result<Vec<ScriptFieldSchema>, ScriptError>>,
    data: OnceCell<Result<ScriptAssetSources, String>>,
}

impl<'a> TypedDataBindings<'a> {
    pub(crate) fn new(project: &'a Path, script_entry: &str) -> Result<Self, ScriptError> {
        let entry = contained_file(project, Path::new(script_entry), "ScriptEntryMissing").ok();
        let mut vfs = Vfs::new();
        vfs.mount(0, Arc::new(OsDirectoryMount::new(project)));
        let vfs = VfsScriptSourceLoader::from_vfs(Arc::new(vfs), &[])?;
        let loader = Arc::new(BehaviourSchemaLoader { project: project.to_owned(), entry, vfs });
        let cache = ScriptSchemaCache::with_loader(loader.clone());
        Ok(Self { project, scripts: OnceCell::new(), loader, cache, schemas: HashMap::new(), data: OnceCell::new() })
    }

    pub(crate) fn check(&mut self, scene_path: &Path, scene: &mut SceneAsset) -> Result<bool, ProjectError> {
        let mut changed = false;
        for entity in &mut scene.entities {
            for slot in &mut entity.scripts {
                let path = match slot.script_guid.filter(|guid| !guid.is_zero()) {
                    Some(guid) => {
                        let Some(path) = self.scripts.get_or_init(|| ScriptAssetIndex::scan(self.project)).as_ref().ok().and_then(|index| index.path_of(guid)) else { continue; };
                        path.to_owned()
                    }
                    None => {
                        let Ok(path) = relative_path(Path::new(&slot.script_path)) else { continue; };
                        slash(&path)
                    }
                };
                let fields = self.schemas.entry(path.clone()).or_insert_with(|| match self.cache.query(None, &path) {
                    Ok(schema) => Ok(schema.fields.into_iter().filter(|field| field.data_schema.is_some()).collect()),
                    Err(error) if invalid_declaration(&error) => Err(error),
                    Err(error) if self.loader.declares_data(&path) => Err(ScriptError::Js(format!("cannot inspect declared dataSchema: {error}"))),
                    Err(error) => {
                        eprintln!("warning: {path}: could not inspect script fields: {error}");
                        Ok(Vec::new())
                    }
                });
                let location = |message: &str| ProjectError::at("TypedDataBindingInvalid", scene_path,
                    format!("entity {} ({}) script slot {} ({path}): {message}", entity.stable_id, entity.name, slot.slot_id));
                for field in fields.as_ref().map_err(|error| location(&error.to_string()))? {
                    let expected = field.data_schema.as_deref().expect("typed data field");
                    let field_error = |message: &str| location(&format!("field {}: {message}", field.name));
                    let mut entries = slot.fields.iter_mut().filter(|entry| entry.name == field.name);
                    let saved = entries.next().map(|entry| &mut entry.value);
                    if entries.next().is_some() { return Err(field_error("duplicate saved field")); }
                    let value = saved.as_deref().unwrap_or(&field.default);
                    let ScriptFieldValue::AssetRef { guid, path: hint } = value else { return Err(field_error("expected a structured data asset reference")); };
                    if guid.is_none() && hint.is_empty() { continue; }
                    let data = self.data.get_or_init(|| ScriptAssetSources::from_project(self.project).map_err(|source_error| {
                        me_asset::project_data::validate(self.project).err().map_or(source_error, |error| error.to_string())
                    })).as_ref().map_err(|error| field_error(error))?;
                    let canonical = data.resolve_data_reference(*guid, hint, expected).map_err(|error| field_error(&error))?;
                    if let Some(ScriptFieldValue::AssetRef { path, .. }) = saved && path.as_str() != canonical {
                        *path = canonical.to_owned();
                        changed = true;
                    }
                }
            }
        }
        Ok(changed)
    }
}

fn invalid_declaration(error: &ScriptError) -> bool {
    matches!(error, ScriptError::Fault(fault) if matches!(fault.kind, ScriptFaultKind::InvalidDataSchema
        | ScriptFaultKind::TsUnsupportedSyntax { feature: "invalid dataSchema name" | "invalid dataSchema default" | "dataSchema requires an asset field" }))
}

struct BehaviourSchemaLoader {
    project: PathBuf,
    entry: Option<PathBuf>,
    vfs: VfsScriptSourceLoader,
}

impl BehaviourSchemaLoader {
    // A legacy module may need host globals. If evaluation failed, inspect its emitted code
    // without running the project entry or treating comments and string contents as declarations.
    fn declares_data(&self, path: &str) -> bool {
        if contained_file(&self.project, Path::new(path), "ScriptMissing").is_err() { return false; }
        let Ok(module) = self.vfs.load(None, path) else { return false; };
        let js = module.executable_js;
        if !js.contains("dataSchema") { return false; }
        let Some(tree) = crate::script_imports::javascript_parser().ok().and_then(|mut parser| parser.parse(&js, None)) else { return true; };
        let mut nodes = vec![tree.root_node()];
        while let Some(node) = nodes.pop() {
            if node.kind() == "object" {
                let mut schema = false;
                let mut typed = false;
                for property in node.named_children(&mut node.walk()) {
                    let key = match property.kind() {
                        "pair" => property.child_by_field_name("key"),
                        "method_definition" => property.child_by_field_name("name"),
                        "shorthand_property_identifier" => Some(property),
                        _ => None,
                    };
                    if let Some(key) = key {
                        match js[key.byte_range()].trim_matches(['\'', '"']) {
                            "dataSchema" => schema = true,
                            "type" => typed = true,
                            _ => {}
                        }
                    }
                }
                if schema && typed { return true; }
            }
            nodes.extend(node.named_children(&mut node.walk()));
        }
        false
    }
}

impl ScriptSourceLoader for BehaviourSchemaLoader {
    fn load(&self, guid: Option<me_base::AssetGuid>, hint: &str) -> Result<LoadedScriptModule, ScriptError> {
        let source = contained_file(&self.project, Path::new(hint), "ScriptMissing").map_err(|error| ScriptError::Js(error.to_string()))?;
        if self.entry.as_ref() == Some(&source) { return Err(ScriptError::Js("schema inspection cannot evaluate the project entry".into())); }
        self.vfs.load(guid, hint)
    }
}
