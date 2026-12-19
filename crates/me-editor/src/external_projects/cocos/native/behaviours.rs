//! Author component behaviour and local entity fields without looking up
//! potentially duplicated names. All indices are checked against the selected
//! source revision before any behaviour is added to the native document.
use super::{convert::entity_id, ports::Ports};
use crate::external_projects::cocos::Scene;
use me_script::{ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Behaviour {
    owner_component: usize,
    script: String,
    guid_bytes: [u8; 16],
    #[serde(default)]
    entity_fields: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Field {
    name: String,
    target: Target,
}

/// Follow a Node or component field through its owning Node's real child list.
/// sourceNode is an assertion, never an unchecked alternative way to select.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Target {
    reference: String,
    #[serde(default)]
    children: Vec<usize>,
    source_node: usize,
}

impl Target {
    pub(super) fn resolve(&self, src: &Scene, owner: usize) -> Result<u64, String> {
        let fail = || {
            format!(
                "Unresolved node field {owner}.{} {:?} -> {} in {}",
                self.reference, self.children, self.source_node, src.path
            )
        };
        if self.children.len() > 256
            || self.reference.is_empty()
            || self.reference.len() > 256
            || !src.component(owner).is_some_and(|c| c.enabled)
        {
            return Err(fail());
        }
        let root = src
            .objects
            .get(owner)
            .and_then(|c| c.get(&self.reference))
            .and_then(|o| o.get("__id__"))
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(fail)?;
        let mut node = src
            .node(root)
            .or_else(|| {
                src.component(root)
                    .and_then(|component| src.node(component.node_index))
            })
            .ok_or_else(fail)?;
        for &index in &self.children {
            node = node
                .children
                .get(index)
                .and_then(|child| src.node(*child))
                .filter(|child| child.parent == Some(node.object_index))
                .ok_or_else(fail)?;
        }
        if node.object_index != self.source_node {
            return Err(fail());
        }
        Ok(entity_id(node.object_index))
    }
}

impl Behaviour {
    pub(super) fn attach(
        &self,
        ports: &mut Ports,
        project: &Path,
        folder: &Path,
        src: &Scene,
        scene: &mut me_scene::SceneAsset,
    ) -> Result<Value, String> {
        let n = self.owner_component;
        let owner = src
            .component(n)
            .filter(|c| c.enabled)
            .ok_or_else(|| format!("Invalid native behaviour owner {n}"))?;
        if self.entity_fields.len() > 256 {
            return Err("Too many native entity fields".into());
        }
        let mut fields = Vec::with_capacity(self.entity_fields.len());
        let mut names = HashSet::new();
        let mut references = serde_json::Map::new();
        for field in &self.entity_fields {
            let name = &field.name;
            if !me_script::is_valid_script_field_name(name) || !names.insert(name) {
                return Err(format!("Invalid or duplicate script field {name}"));
            }
            let id = field.target.resolve(src, n)?;
            if !scene.entities.iter().any(|e| e.stable_id == id) {
                return Err(format!("Missing native entity for field {name}"));
            }
            fields.push(ScriptFieldEntry {
                name: name.clone(),
                value: ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(id)),
            });
            references.insert(name.clone(), json!(id));
        }
        let record = scene
            .entities
            .iter_mut()
            .find(|e| e.stable_id == entity_id(owner.node_index))
            .ok_or("Missing native behaviour host")?;
        let (path, guid, slot) =
            ports.install_script(project, folder, record, &self.script, self.guid_bytes)?;
        record
            .scripts
            .iter_mut()
            .find(|s| s.slot_id == slot)
            .ok_or("Missing installed script slot")?
            .fields = fields;
        Ok(
            json!({"type":"behaviour","ownerComponent":n,"entity":record.stable_id,"script":path,"guid":guid.to_string(),"slot":slot,"entityFields":references}),
        )
    }
}
