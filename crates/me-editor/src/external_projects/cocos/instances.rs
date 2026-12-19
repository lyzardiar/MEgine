//! Materialize a private object table for the static preview. Every reference in
//! an instance (including override values) is relocated in its declaring table.
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Value, json};

use super::references::{ResolvedAsset, local_index};
use super::scene::{prefab_instance_root, read_objects, serialized_root};
use super::{AssetIndex, Issue, Scene, Source};

mod overrides;
#[cfg(test)]
mod tests;

const MAX_OBJECTS: usize = 100_000;
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 16;
const MAX_OPERATIONS: usize = 100_000;

pub(super) fn expand(
    scene: &Scene,
    source: &Source,
    assets: &AssetIndex,
) -> Result<Option<Scene>, Issue> {
    if !scene
        .nodes
        .iter()
        .any(|node| prefab_instance_root(&scene.objects, node.object_index).is_some())
    {
        return Ok(None);
    }
    let asset = assets
        .entries()
        .iter()
        .find(|entry| entry.path == scene.path)
        .ok_or_else(|| Issue::new("warning", "MISSING_ASSET", &scene.path))?;
    let mut builder = Builder {
        source,
        assets,
        objects: Vec::new(),
        cache: HashMap::new(),
        maps: HashMap::new(),
        stack: vec![scene.path.clone()],
        issues: Vec::new(),
        bytes: 0,
        operations: 0,
    };
    builder.check()?;
    for (index, object) in scene.objects.iter().enumerate() {
        if index % 256 == 0 {
            builder.check()?;
        }
        builder.charge(encoded_size(object))?;
        let mut object = object.clone();
        relocate(&mut object, &|i| (i < scene.objects.len()).then_some(i));
        builder.objects.push(object);
    }
    builder.document(scene.root)?;
    builder.check()?;
    let mut result = Scene::from_objects(
        source,
        asset,
        assets,
        builder.objects,
        scene.design_resolution,
    )?;
    result.issues.extend(builder.issues);
    Ok(Some(result))
}

struct Template {
    objects: Vec<Value>,
    root: usize,
    bytes: usize,
}

struct Builder<'a> {
    source: &'a Source,
    assets: &'a AssetIndex,
    objects: Vec<Value>,
    cache: HashMap<String, Rc<Template>>,
    maps: HashMap<usize, TargetMap>,
    stack: Vec<String>,
    issues: Vec<Issue>,
    bytes: usize,
    operations: usize,
}

type TargetMap = HashMap<String, Endpoint>;
#[derive(Clone, Copy, PartialEq)]
enum Endpoint {
    Object(usize),
    Scope(usize),
    Ambiguous,
}

fn bind(map: &mut TargetMap, id: &Value, endpoint: Endpoint) {
    if let Some(id) = id.as_str().filter(|s| !s.is_empty() && s.len() <= 1024) {
        let old = map.entry(id.to_owned()).or_insert(endpoint);
        if *old != endpoint {
            *old = Endpoint::Ambiguous;
        }
    }
}

fn relocate(value: &mut Value, index: &impl Fn(usize) -> Option<usize>) {
    match value {
        Value::Object(fields) if fields.contains_key("__id__") => {
            if let Some(i) = fields["__id__"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
            {
                // An invalid local reference must never become valid after another
                // prefab is appended to this table.
                fields.insert("__id__".into(), json!(index(i).unwrap_or(usize::MAX)));
            }
        }
        Value::Object(fields) => fields.values_mut().for_each(|v| relocate(v, index)),
        Value::Array(items) => items.iter_mut().for_each(|v| relocate(v, index)),
        _ => {}
    }
}

fn encoded_size<T: serde::Serialize + ?Sized>(value: &T) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).expect("JSON values serialize to a counting writer");
    count.0
}

impl Builder<'_> {
    fn path(&self) -> &str {
        self.stack.last().map(String::as_str).unwrap_or_default()
    }

    fn check(&self) -> Result<(), Issue> {
        self.source
            .check_cancelled()
            .map_err(|error| error.issue(self.path()))
    }

    fn limit(&self, field: &str, max: usize) -> Issue {
        let mut issue = Issue::new("warning", "LIMIT_EXCEEDED", self.path());
        issue.property_path = Some(field.into());
        issue.raw_token = Some(json!({"limit":max}));
        issue
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Issue> {
        self.bytes = self.bytes.saturating_add(bytes);
        if self.bytes > MAX_BYTES {
            return Err(self.limit("prefabExpandedBytes", MAX_BYTES));
        }
        Ok(())
    }

    fn tick(&mut self) -> Result<(), Issue> {
        self.operations += 1;
        if self.operations > MAX_OPERATIONS {
            return Err(self.limit("prefabOperations", MAX_OPERATIONS));
        }
        if self.operations % 128 == 0 {
            self.check()?;
        }
        Ok(())
    }

    fn warn(&mut self, code: &'static str, index: usize, field: &str) {
        let issue = self.row_issue(code, index, field);
        self.issues.push(issue);
    }

    fn row_issue(&self, code: &'static str, index: usize, field: &str) -> Issue {
        let mut issue = Issue::new("warning", code, self.path());
        issue.property_path = Some(field.into());
        let mut details = json!({"previewObjectIndex":index});
        let row = &self.objects[index];
        for (name, value) in [
            ("propertyPath", &row["propertyPath"]),
            ("localID", &row["localID"]),
        ] {
            if let Some(parts) = value.as_array().filter(|parts| {
                parts.len() <= 16
                    && parts
                        .iter()
                        .all(|part| part.as_str().is_some_and(|s| s.len() <= 128))
            }) {
                details[name] = json!(parts);
            }
        }
        issue.raw_token = Some(details);
        issue
    }

    fn ref_index(&self, value: &Value) -> Option<usize> {
        local_index(value).filter(|&i| i < self.objects.len())
    }

    fn load(&mut self, path: &str) -> Result<Rc<Template>, Issue> {
        if let Some(template) = self.cache.get(path).cloned() {
            self.charge(template.bytes)?;
            return Ok(template);
        }
        let bytes = self
            .source
            .file(path)
            .map_err(|e| e.issue(path))?
            .ok_or_else(|| Issue::new("warning", "PREFAB_INSTANCE_MISSING", path))?;
        self.charge(bytes.len())?;
        let objects = read_objects(&bytes, path)?;
        let root = serialized_root(&objects, true)
            .ok_or_else(|| Issue::new("warning", "INVALID_PREFAB_ROOT", path))?;
        let template = Rc::new(Template {
            objects,
            root,
            bytes: bytes.len(),
        });
        self.cache.insert(path.into(), Rc::clone(&template));
        Ok(template)
    }

    // Process one declaring document bottom-up. Nested scopes are kept separate
    // even when two siblings instantiate the same cached prefab.
    fn document(&mut self, root: usize) -> Result<TargetMap, Issue> {
        let mut map = TargetMap::new();
        let mut stack = vec![root];
        let mut visited = HashSet::new();
        let mut cross = Vec::new();
        while let Some(index) = stack.pop() {
            self.tick()?;
            if !visited.insert(index) {
                continue;
            }
            let node = &self.objects[index];
            if node["__type__"] != "cc.Node" && node["__type__"] != "cc.Scene" {
                continue;
            }
            if let Some(info_index) = self.ref_index(&node["_prefab"]) {
                let rows = self.edges(info_index, "targetOverrides")?;
                if index == root {
                    cross.extend(rows);
                } else {
                    // Prefab.onLoaded and Scene._load invoke applyTargetOverrides
                    // only on the declaring document root. A nested asset's OWN
                    // root is handled separately when that asset is expanded.
                    for row in rows {
                        self.inactive_cross(row);
                    }
                }
                if let Some((info, instance)) = prefab_instance_root(&self.objects, index) {
                    let asset = &info["asset"];
                    let uuid = asset["__uuid__"]
                        .as_str()
                        .filter(|id| {
                            id.len() <= 128
                                && asset.get("__id__").is_none()
                                && asset
                                    .get("__expectedType__")
                                    .is_none_or(|ty| ty == "cc.Prefab")
                        })
                        .map(str::to_owned);
                    let alias = info["fileId"]
                        .as_str()
                        .filter(|id| id.len() <= 1024)
                        .map(str::to_owned);
                    bind(&mut map, &instance["fileId"], Endpoint::Scope(index));
                    let instance_index = local_index(&info["instance"]).unwrap();
                    self.instance(index, instance_index, uuid.as_deref(), alias.as_deref())?;
                    continue;
                }
                bind(
                    &mut map,
                    &self.objects[info_index]["fileId"],
                    Endpoint::Object(index),
                );
            }
            for component in self.edges(index, "_components")? {
                if let Some(meta) = self.ref_index(&self.objects[component]["__prefab"]) {
                    bind(
                        &mut map,
                        &self.objects[meta]["fileId"],
                        Endpoint::Object(component),
                    );
                }
            }
            for child in self.edges(index, "_children")?.into_iter().rev() {
                if self.objects[child]
                    .get("_parent")
                    .is_none_or(|r| local_index(r) == Some(index))
                {
                    stack.push(child);
                }
            }
        }
        for row in cross {
            self.tick()?;
            self.cross_override(row);
        }
        Ok(map)
    }

    fn edges(&mut self, index: usize, field: &str) -> Result<Vec<usize>, Issue> {
        let Some(values) = self.objects[index][field].as_array() else {
            return Ok(Vec::new());
        };
        let count = values.len();
        self.operations = self.operations.saturating_add(count);
        if self.operations > MAX_OPERATIONS {
            return Err(self.limit("prefabOperations", MAX_OPERATIONS));
        }
        if count > 128 {
            self.check()?;
        }
        Ok(values.iter().filter_map(|v| self.ref_index(v)).collect())
    }

    fn instance(
        &mut self,
        node: usize,
        instance: usize,
        uuid: Option<&str>,
        alias: Option<&str>,
    ) -> Result<(), Issue> {
        self.check()?;
        let path = match uuid.map(|id| self.assets.resolve_typed(id, Some("cc.Prefab"))) {
            Some(ResolvedAsset::Found(asset)) if asset.importer == "gltf-scene" => {
                // The UUID points to a generated model scene. It is a valid
                // reference, but the container bytes are not a JSON prefab.
                let mut issue =
                    self.row_issue("MODEL_INSTANCE_PREVIEW_UNAVAILABLE", node, "_prefab.asset");
                issue.message = Some("The model subasset is indexed. Its generated 3D objects are unavailable in this 2D preview.".into());
                self.issues.push(issue);
                return Ok(());
            }
            Some(ResolvedAsset::Found(asset)) => asset.path.clone(),
            _ => {
                self.warn("PREFAB_INSTANCE_UNRESOLVED", node, "_prefab.asset");
                return Ok(());
            }
        };
        if self.stack.contains(&path) {
            self.warn("PREFAB_INSTANCE_CYCLE", node, "_prefab.asset");
            return Ok(());
        }
        if self.stack.len() > MAX_DEPTH {
            return Err(self.limit("prefabInstanceDepth", MAX_DEPTH));
        }
        let template = match self.load(&path) {
            Ok(template) => template,
            Err(error)
                if matches!(
                    error.code,
                    "INVALID_SCENE" | "INVALID_PREFAB_ROOT" | "PREFAB_INSTANCE_MISSING"
                ) =>
            {
                self.issues.push(error);
                self.warn("PREFAB_INSTANCE_UNRESOLVED", node, "_prefab.asset");
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let start = self.objects.len();
        let count = template.objects.len();
        if start.saturating_add(count - 1) > MAX_OBJECTS {
            return Err(self.limit("prefabExpandedObjects", MAX_OBJECTS));
        }
        let index = |i| {
            if i >= count {
                None
            } else if i == template.root {
                Some(node)
            } else {
                Some(start + i - usize::from(i > template.root))
            }
        };
        for (i, value) in template.objects.iter().enumerate() {
            if i % 256 == 0 {
                self.check()?;
            }
            let mut value = value.clone();
            relocate(&mut value, &index);
            if i == template.root {
                for key in ["_parent", "_id", "_objFlags", "__editorExtras__"] {
                    if let Some(old) = self.objects[node].get(key) {
                        value[key] = old.clone();
                    } else if let Some(fields) = value.as_object_mut() {
                        fields.remove(key);
                    }
                }
                self.objects[node] = value;
            } else {
                self.objects.push(value);
            }
        }
        self.stack.push(path);
        let mut map = self.document(node)?;
        self.stack.pop();
        if let Some(id) = alias {
            bind(&mut map, &json!(id), Endpoint::Object(node));
        }
        self.maps.insert(node, map);
        self.apply_instance(node, instance)
    }
}
