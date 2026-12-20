//! Materialise UI created by a ported onLoad. These are ordinary authoring
//! records, so hierarchy, script inspection and native builds need no adapter.
use super::super::Scene;
use super::{
    convert::{blank_record, entity_id},
    ports::Ports,
};
use me_scene::{EntityRecord, RectTransform, SceneAsset, UiButton, UiImage, UiText};
use me_script::{ScriptFieldEntry, ScriptFieldValue};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct GeneratedUi {
    pub(super) owner_component: usize,
    #[serde(default)]
    prepend: bool,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Node {
    key: u16,
    parent: Option<u16>,
    name: String,
    rect: RectTransform,
    fill: Option<[f32; 4]>,
    label: Option<UiText>,
    #[serde(default)]
    button: bool,
    #[serde(default = "default_active")]
    active: bool,
    script: Option<Script>,
}

fn default_active() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Script {
    path: String,
    guid_bytes: [u8; 16],
    #[serde(default)]
    scene_fields: Vec<SceneField>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneField {
    name: String,
    document: String,
}

impl Script {
    fn attach(
        &self,
        ports: &mut Ports,
        project: &Path,
        folder: &Path,
        child: &mut EntityRecord,
        owner: usize,
    ) -> Result<Value, String> {
        if self.scene_fields.len() > 256 {
            return Err("Too many native script fields".into());
        }
        let mut fields = Vec::with_capacity(self.scene_fields.len());
        let mut destinations = serde_json::Map::new();
        for field in &self.scene_fields {
            if !me_script::is_valid_script_field_name(&field.name)
                || destinations.contains_key(&field.name)
            {
                return Err(format!("Invalid or duplicate script field {}", field.name));
            }
            let path = ports.scene_path(&field.document)?;
            destinations.insert(
                field.name.clone(),
                json!({"document":field.document,"path":path}),
            );
            fields.push(ScriptFieldEntry {
                name: field.name.clone(),
                value: ScriptFieldValue::Str(path),
            });
        }
        let (path, guid, slot) =
            ports.install_script(project, folder, child, &self.path, self.guid_bytes)?;
        let mut report = json!({"type":"uiScript","ownerComponent":owner,"entity":child.stable_id,
            "slot":slot,"script":path,"guid":guid.to_string()});
        if !fields.is_empty() {
            child
                .scripts
                .iter_mut()
                .find(|s| s.slot_id == slot)
                .ok_or("Missing installed script slot")?
                .fields = fields;
            report["sceneFields"] = Value::Object(destinations);
        }
        Ok(report)
    }
}

// Reserved disjoint range for controls materialised at import. Use the
// same address for the authored entity and every native script reference.
pub(super) fn control_id(owner: usize, key: u16) -> Result<u64, String> {
    let component = u32::try_from(owner).map_err(|_| "Invalid generated UI owner")?;
    Ok((1u64 << 51) | (u64::from(component) << 16) | u64::from(key))
}

impl GeneratedUi {
    pub(super) fn attach(
        &self,
        ports: &mut Ports,
        project: &Path,
        folder: &Path,
        src: &Scene,
        scene: &mut SceneAsset,
    ) -> Result<Vec<Value>, String> {
        let invalid = || {
            format!(
                "Invalid native UI group on {} in {}",
                self.owner_component, src.path
            )
        };
        if self.nodes.is_empty() || self.nodes.len() > 1024 {
            return Err(invalid());
        }
        let owner = src
            .component(self.owner_component)
            .filter(|c| c.enabled)
            .ok_or_else(invalid)?;
        let parent = entity_id(owner.node_index);
        let host = scene
            .entities
            .iter()
            .find(|e| e.stable_id == parent && e.rect_transform.is_some())
            .ok_or_else(invalid)?;
        let layer = host.layer;
        let existing = scene
            .entities
            .iter_mut()
            .filter(|e| e.parent_id == Some(parent));
        let first = if self.prepend {
            let roots = self
                .nodes
                .iter()
                .filter(|node| node.parent.is_none())
                .count() as u32;
            for child in existing {
                child.sibling_index = child.sibling_index.checked_add(roots).ok_or_else(invalid)?;
            }
            0
        } else {
            existing
                .map(|e| e.sibling_index)
                .max()
                .map_or(Some(0), |i| i.checked_add(1))
                .ok_or_else(invalid)?
        };
        let mut next = HashMap::from([(None, (parent, first, 0_usize))]);
        let mut report = Vec::new();
        let template = blank_record();
        let mut created = Vec::new();
        for node in &self.nodes {
            if node.button && (node.fill.is_none() || node.script.is_none()) {
                return Err(format!(
                    "Generated button {} requires both fill and script in {}",
                    node.key, src.path
                ));
            }
            if node.name.trim().is_empty()
                || node.name.len() > 256
                || node.name.chars().any(char::is_control)
                || node.fill.is_some() && node.label.is_some()
                || node
                    .fill
                    .is_some_and(|rgba| rgba.iter().any(|v| !(0.0..=1.0).contains(v)))
                || node.label.as_ref().is_some_and(|label| {
                    label.font.is_some()
                        || !label.fallback_fonts.is_empty()
                        || !label.inline_sprite_bindings.is_empty()
                        || !(1.0..=1024.0).contains(&label.font_size)
                })
            {
                return Err(invalid());
            }
            let id = control_id(self.owner_component, node.key)?;
            let mut child = template.clone();
            child.name = node.name.clone();
            child.stable_id = id;
            child.layer = layer;
            child.active = node.active;
            let (parent_id, sibling, depth) = next.get_mut(&node.parent).ok_or_else(invalid)?;
            child.parent_id = Some(*parent_id);
            child.sibling_index = *sibling;
            *sibling = sibling.checked_add(1).ok_or_else(invalid)?;
            let depth = *depth + 1;
            if depth > 32 || next.insert(Some(node.key), (id, 0, depth)).is_some() {
                return Err(invalid());
            }
            let [x, y] = node.rect.anchored_position;
            child.translation = [x, y, 0.0];
            child.rect_transform = Some(node.rect);
            child.ui_image = node.fill.map(|color| UiImage {
                color,
                raycast_target: node.button,
                ..Default::default()
            });
            child.ui_text = node.label.clone();
            child.ui_button = node.button.then(UiButton::default);
            if let Some(script) = &node.script {
                report.push(script.attach(
                    ports,
                    project,
                    folder,
                    &mut child,
                    owner.object_index,
                )?);
            }
            let mut entry = json!({"key":node.key,"name":node.name,"entity":id});
            if node.button {
                entry["button"] = json!(true);
            }
            if !node.active {
                entry["active"] = json!(false);
            }
            created.push(entry);
            scene.entities.push(child);
        }
        report.push(json!({"type":"generatedUi","ownerComponent":owner.object_index,"sourceNode":owner.node_index,
            "parent":parent,"nodes":created}));
        Ok(report)
    }
}
