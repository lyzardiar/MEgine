//! Materialise UI created by a ported onLoad. These are ordinary authoring
//! records, so hierarchy, script inspection and native builds need no adapter.
use super::super::Scene;
use super::{
    convert::{blank_record, entity_id},
    ports::Ports,
};
use me_scene::{RectTransform, SceneAsset, UiImage, UiText};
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
    script: Option<Script>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Script {
    path: String,
    guid_bytes: [u8; 16],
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
                raycast_target: false,
                ..Default::default()
            });
            child.ui_text = node.label.clone();
            if let Some(b) = &node.script {
                let (path, guid, slot) =
                    ports.install_script(project, folder, &mut child, &b.path, b.guid_bytes)?;
                report.push(
                    json!({"type":"uiScript","ownerComponent":owner.object_index,"entity":id,
                    "slot":slot,"script":path,"guid":guid.to_string()}),
                );
            }
            created.push(json!({"key":node.key,"name":node.name,"entity":id}));
            scene.entities.push(child);
        }
        report.push(json!({"type":"generatedUi","ownerComponent":owner.object_index,"sourceNode":owner.node_index,
            "parent":parent,"nodes":created}));
        Ok(report)
    }
}
