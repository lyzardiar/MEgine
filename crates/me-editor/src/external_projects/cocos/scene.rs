use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};
use serde::de::{self, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserializer, Serialize};
use serde_json::{Value, json};

use super::assets::is_script_importer;
use super::preview::Prepared;
use super::references::{ReferenceScanner, ResolvedAsset, local_index};
use super::{Asset, AssetIndex, Issue, Reference, Source};

#[cfg(test)]
mod tests;

const MAX_OBJECTS: usize = 100_000;
const MAX_DEPTH: usize = 256;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Node {
    pub id: String,
    pub name: String,
    pub object_index: usize,
    pub parent: Option<usize>,
    pub parent_id: Option<String>,
    pub children: Vec<usize>,
    pub components: Vec<usize>,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub world: Mat4,
    pub layer: u32,
    pub active: bool,
    pub active_in_hierarchy: bool,
    pub serialized_id: Option<String>,
    pub stable_id: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefab_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefab_asset_path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Component {
    pub id: String,
    pub object_index: usize,
    pub node_index: usize,
    pub node_id: String,
    pub raw_type: String,
    pub display_name: String,
    pub enabled: bool,
    pub support: &'static str,
    pub script_path: Option<String>,
    pub serialized_id: Option<String>,
    pub stable_id: bool,
}

#[derive(Debug)]
pub(crate) struct Scene {
    pub id: String,
    pub path: String,
    pub name: String,
    pub root: usize,
    pub objects: Vec<Value>,
    pub nodes: Vec<Node>,
    pub components: Vec<Component>,
    pub references: Vec<Reference>,
    pub issues: Vec<Issue>,
    pub design_resolution: Option<[f32; 2]>,
    pub preview: Option<Prepared>,
    /// Raw hierarchy and references kept separately from the effective instance view.
    pub serialized: Option<Box<Scene>>,
    node_slots: Vec<Option<usize>>,
    component_slots: Vec<Option<usize>>,
}

impl Scene {
    pub fn node(&self, object_index: usize) -> Option<&Node> { self.nodes.get(self.node_slots.get(object_index).copied().flatten()?) }

    pub fn component(&self, object_index: usize) -> Option<&Component> { self.components.get(self.component_slots.get(object_index).copied().flatten()?) }

    pub fn node_path(&self, object_index: usize) -> Option<String> {
        let mut node = self.node(object_index)?;
        let mut names = Vec::new();
        while let Some(parent) = node.parent {
            names.push(node.name.as_str());
            node = self.node(parent)?;
        }
        if names.is_empty() { return Some(self.name.clone()); }
        names.reverse();
        Some(names.join("/"))
    }

    pub(in crate::external_projects) fn read(source: &Source, assets: &AssetIndex, asset: &Asset, design_resolution: Option<[f32; 2]>) -> Result<Self, Issue> {
        let bytes = source.file(&asset.path).map_err(|error| error.issue(&asset.path))?.ok_or_else(|| Issue::new("warning", "SCENE_MISSING", &asset.path))?;
        let objects = read_objects(&bytes, &asset.path)?;
        Self::from_objects(source, asset, assets, objects, design_resolution)
    }

    pub(super) fn from_objects(source: &Source, asset: &Asset, assets: &AssetIndex, objects: Vec<Value>, design_resolution: Option<[f32; 2]>) -> Result<Self, Issue> {
        source.check_cancelled().map_err(|error| error.issue(&asset.path))?;
        let prefab = asset.path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("prefab"));
        let root = serialized_root(&objects, prefab).ok_or_else(|| {
            let mut issue = Issue::new("warning", if prefab { "INVALID_PREFAB_ROOT" } else { "INVALID_SCENE_ROOT" }, &asset.path);
            issue.property_path = Some(if prefab { "data" } else { "scene" }.into());
            issue
        })?;
        let name = nonempty_str(&objects[root]["_name"]).unwrap_or_else(|| asset.path.rsplit('/').next().unwrap_or(&asset.path)).to_owned();
        let mut scene = Self {
            id: asset.id.clone(), path: asset.path.clone(), name, root, node_slots: vec![None; objects.len()], component_slots: vec![None; objects.len()],
            objects, nodes: Vec::new(), components: Vec::new(), references: Vec::new(), issues: Vec::new(), design_resolution, preview: None, serialized: None,
        };
        let (ids, stable) = object_ids(&scene.id, &scene.objects);
        let mut hierarchy = Hierarchy { scene: &mut scene, assets, ids: &ids, stable: &stable, visiting: vec![false; ids.len()] };
        hierarchy.node(root, None, 1, Mat4::IDENTITY, true);
        let scanner = ReferenceScanner { assets, ids: &ids, objects: &scene.objects };
        for (index, object) in scene.objects.iter().enumerate() {
            if index % 256 == 0 { source.check_cancelled().map_err(|error| error.issue(&asset.path))?; }
            if !object.is_object() {
                let mut issue = Issue::new("warning", "INVALID_SCENE_OBJECT", &scene.path);
                issue.object_id = Some(ids[index].clone());
                issue.raw_token = Some(json!(index));
                scene.issues.push(issue);
                continue;
            }
            scanner.scan(index, &mut scene.references);
        }
        scene.issues.extend(scene.references.iter().filter_map(|reference| reference.issue(&scene.path)));
        Ok(scene)
    }
}

struct Hierarchy<'a> {
    scene: &'a mut Scene,
    assets: &'a AssetIndex,
    ids: &'a [String],
    stable: &'a [bool],
    visiting: Vec<bool>,
}

impl Hierarchy<'_> {
    fn node(&mut self, index: usize, parent: Option<usize>, depth: usize, parent_world: Mat4, parent_active: bool) {
        let value = &self.scene.objects[index];
        let instance = prefab_instance_root(&self.scene.objects, index);
        let overrides = instance.map(|(info, instance)| root_overrides(&self.scene.objects, info, instance)).unwrap_or_default();
        let field = |key: &str| overrides.get(key).copied().unwrap_or(&value[key]);
        let position = axes(field("_lpos"), [0.0; 3]);
        let rotation = axes(field("_lrot"), [0.0, 0.0, 0.0, 1.0]);
        let scale = axes(field("_lscale"), [1.0; 3]);
        let orientation = Quat::from_array(rotation);
        let length_squared = orientation.length_squared();
        let orientation = if length_squared.is_finite() && length_squared > 0.0 { orientation.normalize() } else { Quat::IDENTITY };
        let world = parent_world * Mat4::from_scale_rotation_translation(Vec3::from_array(scale), orientation, Vec3::from_array(position));
        let active = field("_active").as_bool().unwrap_or(true);
        let active_in_hierarchy = parent_active && active;
        let children = edge_targets(value, "_children");
        let components = edge_targets(value, "_components");
        let prefab_asset = instance.and_then(|(info, _)| {
            let token = &info["asset"];
            if token.get("__id__").is_some() || token.get("__expectedType__").is_some_and(|ty| ty != "cc.Prefab") { return None; }
            match self.assets.resolve_typed(token["__uuid__"].as_str()?, Some("cc.Prefab")) {
                ResolvedAsset::Found(candidate) => Some(candidate),
                _ => None,
            }
        });
        let prefab_name = prefab_asset.and_then(|candidate| std::path::Path::new(&candidate.path).file_stem()?.to_str());
        let name = nonempty_str(field("_name")).or(prefab_name).unwrap_or(if parent.is_none() { &self.scene.name } else { "Node" }).to_owned();
        let layer = field("_layer").as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or_default();
        let serialized_id = nonempty_str(&value["_id"]).map(str::to_owned);
        let slot = self.scene.nodes.len();
        self.scene.node_slots[index] = Some(slot);
        self.scene.nodes.push(Node {
            id: self.ids[index].clone(), name, object_index: index, parent, parent_id: parent.map(|index| self.ids[index].clone()), children: Vec::new(), components: Vec::new(), position, rotation, scale, world,
            layer, active, active_in_hierarchy, serialized_id, stable_id: self.stable[index],
            prefab_asset_id: prefab_asset.map(|asset| asset.id.clone()), prefab_asset_path: prefab_asset.map(|asset| asset.path.clone()),
        });
        if !world.is_finite() { self.issue(index, "INVALID_TRANSFORM", "_lpos".into(), None); }
        if self.scene.objects[index].get("_children").is_some_and(|v| !v.is_array()) { self.issue(index, "INVALID_HIERARCHY_EDGE", "_children".into(), None); }
        if self.scene.objects[index].get("_components").is_some_and(|v| !v.is_array()) { self.issue(index, "INVALID_COMPONENT_EDGE", "_components".into(), None); }
        for (order, component) in components.into_iter().enumerate() {
            if let Some(component) = self.component(index, order, component) { self.scene.nodes[slot].components.push(component); }
        }
        self.visiting[index] = true;
        for (order, target) in children.into_iter().enumerate() {
            let Some(child) = self.child(index, order, target) else { continue; };
            if depth == MAX_DEPTH {
                let mut issue = limit(&self.scene.path, "hierarchyDepth", depth + 1, MAX_DEPTH);
                issue.object_id = Some(self.ids[index].clone());
                self.scene.issues.push(issue);
                break;
            }
            self.scene.nodes[slot].children.push(child);
            self.node(child, Some(index), depth + 1, world, active_in_hierarchy);
        }
        self.visiting[index] = false;
    }

    fn child(&mut self, parent: usize, order: usize, child: Option<usize>) -> Option<usize> {
        let property = format!("_children[{order}]");
        let Some(child) = child.filter(|child| self.scene.objects.get(*child).is_some_and(|object| matches!(object_type(object), Some("cc.Node" | "cc.Scene")))) else {
            self.issue(parent, "INVALID_HIERARCHY_EDGE", property, child.map(|child| json!(child)));
            return None;
        };
        let declared = self.scene.objects[child].get("_parent");
        let code = if self.visiting[child] {
            "HIERARCHY_CYCLE"
        } else if object_type(&self.scene.objects[child]) != Some("cc.Node") {
            "INVALID_HIERARCHY_EDGE"
        } else if self.scene.node_slots[child].is_some() {
            "MULTIPLE_PARENTS"
        } else if declared.is_some_and(|value| local_index(value) != Some(parent)) {
            "PARENT_MISMATCH"
        } else {
            return Some(child);
        };
        self.issue(parent, code, property, Some(json!(child)));
        None
    }

    fn component(&mut self, node: usize, order: usize, index: Option<usize>) -> Option<usize> {
        let Some((index, raw_type)) = index.and_then(|index| {
            self.scene.objects.get(index).and_then(object_type).filter(|kind| !matches!(*kind, "cc.Node" | "cc.Scene" | "cc.SceneAsset")).map(|kind| (index, kind))
        }) else {
            self.issue(node, "INVALID_COMPONENT_EDGE", format!("_components[{order}]"), index.map(|index| json!(index)));
            return None;
        };
        let value = &self.scene.objects[index];
        if self.scene.component_slots[index].is_some() || value.get("node").is_some_and(|owner| local_index(owner) != Some(node)) {
            self.issue(node, "COMPONENT_OWNER_MISMATCH", format!("_components[{order}]"), Some(json!(index)));
            return None;
        }
        let script_path = self.assets.resolve(raw_type).filter(|asset| is_script_importer(&asset.importer)).map(|asset| asset.path.clone());
        let support = match raw_type {
            "cc.Canvas" | "cc.Camera" | "cc.UITransform" | "cc.Sprite" => "supported",
            "cc.Widget" | "cc.Label" | "sp.Skeleton" => "partial",
            _ => "unsupported",
        };
        let display_name = script_path.as_deref().and_then(|path| path.rsplit('/').next()).and_then(|file| file.rsplit_once('.').map(|(name, _)| name)).unwrap_or(raw_type).to_owned();
        let component = Component {
            id: self.ids[index].clone(), object_index: index, node_index: node, node_id: self.ids[node].clone(), raw_type: raw_type.into(), display_name,
            enabled: value["_enabled"].as_bool().unwrap_or(true), support,
            script_path, serialized_id: nonempty_str(&value["_id"]).map(str::to_owned), stable_id: self.stable[index],
        };
        if support == "unsupported" {
            let code = if component.script_path.is_some() { "SCRIPT_UNSUPPORTED" } else { "COMPONENT_UNSUPPORTED" };
            self.issue(index, code, "__type__".into(), Some(json!(component.raw_type)));
        }
        self.scene.component_slots[index] = Some(self.scene.components.len());
        self.scene.components.push(component);
        Some(index)
    }

    fn issue(&mut self, index: usize, code: &'static str, property: String, token: Option<Value>) {
        let mut issue = Issue::new("warning", code, &self.scene.path);
        issue.object_id = Some(self.ids[index].clone());
        issue.property_path = Some(property);
        issue.raw_token = token;
        issue.message = match code {
            "SCRIPT_UNSUPPORTED" => Some("Read-only preview exposes the serialized script fields and references."),
            "COMPONENT_UNSUPPORTED" => Some("This component is available for inspection only."),
            "HIERARCHY_CYCLE" => Some("The child edge points to an ancestor and was skipped."),
            "PARENT_MISMATCH" | "MULTIPLE_PARENTS" => Some("The child edge conflicts with its declared parent and was skipped."),
            "COMPONENT_OWNER_MISMATCH" => Some("The component edge conflicts with its declared owner and was skipped."),
            _ => None,
        }.map(str::to_owned);
        self.scene.issues.push(issue);
    }
}

struct BoundedObjects<'a>(&'a mut bool);

impl<'de> Visitor<'de> for BoundedObjects<'_> {
    type Value = Vec<Value>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { formatter.write_str("an array of serialized scene objects") }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
        let mut objects = Vec::new();
        while objects.len() < MAX_OBJECTS {
            let Some(object) = sequence.next_element()? else { return Ok(objects); };
            objects.push(object);
        }
        if sequence.next_element::<IgnoredAny>()?.is_some() {
            *self.0 = true;
            return Err(de::Error::custom("serialized scene object limit exceeded"));
        }
        Ok(objects)
    }
}

pub(super) fn read_objects(bytes: &[u8], path: &str) -> Result<Vec<Value>, Issue> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let mut overflow = false;
    let objects = (&mut deserializer).deserialize_seq(BoundedObjects(&mut overflow)).and_then(|objects| deserializer.end().map(|()| objects));
    objects.map_err(|_| {
        if overflow { limit(path, "sceneObjects", MAX_OBJECTS + 1, MAX_OBJECTS) } else { Issue::new("warning", "INVALID_SCENE", path) }
    })
}

pub(super) fn serialized_root(objects: &[Value], prefab: bool) -> Option<usize> {
    if prefab {
        let asset = objects.first().filter(|value| object_type(value) == Some("cc.Prefab"))?;
        let root = local_index(asset.get("data")?)?;
        return objects.get(root).filter(|object| object_type(object) == Some("cc.Node") && object["_parent"].is_null()).map(|_| root);
    }
    let asset = objects.iter().find(|object| object_type(object) == Some("cc.SceneAsset"))?;
    let root = local_index(asset.get("scene")?)?;
    objects.get(root).filter(|object| object_type(object) == Some("cc.Scene")).map(|_| root)
}

pub(super) fn prefab_instance_root(objects: &[Value], index: usize) -> Option<(&Value, &Value)> {
    let info = objects.get(local_index(&objects[index]["_prefab"])?)?;
    if object_type(info) != Some("cc.PrefabInfo") || local_index(&info["root"]) != Some(index) { return None; }
    let instance = objects.get(local_index(&info["instance"])?)?;
    (object_type(instance) == Some("cc.PrefabInstance")).then_some((info, instance))
}

fn root_overrides<'a>(objects: &'a [Value], info: &Value, instance: &Value) -> BTreeMap<&'a str, &'a Value> {
    let mut overrides = BTreeMap::new();
    let Some(file_id) = nonempty_str(&info["fileId"]) else { return overrides; };
    for edge in instance["propertyOverrides"].as_array().into_iter().flatten() {
        let Some(entry) = local_index(edge).and_then(|i| objects.get(i)) else { continue; };
        if object_type(entry) != Some("CCPropertyOverrideInfo") { continue; }
        let Some(target) = local_index(&entry["targetInfo"]).and_then(|i| objects.get(i)) else { continue; };
        if object_type(target) != Some("cc.TargetInfo") { continue; }
        let Some([id]) = target["localID"].as_array().map(Vec::as_slice) else { continue; };
        let Some([key]) = entry["propertyPath"].as_array().map(Vec::as_slice) else { continue; };
        if id == file_id {
            if let (Some(key), Some(value)) = (key.as_str(), entry.get("value")) { overrides.insert(key, value); }
        }
    }
    overrides
}

fn edge_targets(object: &Value, property: &str) -> Vec<Option<usize>> {
    object[property].as_array().into_iter().flatten().map(local_index).collect()
}

fn object_type(object: &Value) -> Option<&str> { nonempty_str(&object["__type__"]) }

fn nonempty_str(value: &Value) -> Option<&str> { value.as_str().filter(|value| !value.is_empty()) }

fn axes<const N: usize>(value: &Value, defaults: [f32; N]) -> [f32; N] {
    std::array::from_fn(|index| value[["x", "y", "z", "w"][index]].as_f64().map(|n| n as f32).filter(|n| n.is_finite()).unwrap_or(defaults[index]))
}

fn object_ids(scene: &str, objects: &[Value]) -> (Vec<String>, Vec<bool>) {
    let mut counts = BTreeMap::new();
    for value in objects {
        if let Some(id) = nonempty_str(&value["_id"]) { *counts.entry(id).or_insert(0) += 1; }
    }
    let scope = format!("{}:{scene}", scene.len());
    objects.iter().enumerate().map(|(index, value)| match nonempty_str(&value["_id"]) {
        Some(raw) if counts.get(raw) == Some(&1) => (format!("{scope}/id/{raw}"), true),
        _ => (format!("{scope}/object/{index}"), false),
    }).unzip()
}

fn limit(path: &str, property: &str, observed: usize, maximum: usize) -> Issue {
    let mut issue = Issue::new("warning", "LIMIT_EXCEEDED", path);
    issue.property_path = Some(property.into());
    issue.raw_token = Some(json!({"observed": observed, "limit": maximum}));
    issue
}
