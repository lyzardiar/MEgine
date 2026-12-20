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
    #[serde(default)]
    scene_fields: Vec<SceneField>,
    #[serde(default)]
    click_event: Option<ClickEvent>,
    #[serde(default)]
    ensure_canvas_group: bool,
}

/// A single serialized ClickEvent can be replaced with onCanvasClick on its
/// actual button. The original receiver remains the anchor for entity fields.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClickEvent {
    button_component: usize,
    source_node: usize,
    handler: String,
    #[serde(default)]
    data_field: Option<String>,
    #[serde(default)]
    handler_field: Option<String>,
}

struct ResolvedClick<'a> {
    node: usize,
    id: usize,
    handler: &'a str,
    data: &'a str,
}

impl ClickEvent {
    fn resolve<'a>(&self, src: &'a Scene, receiver: usize) -> Result<ResolvedClick<'a>, String> {
        use crate::external_projects::cocos::references::local_index;
        let fail = || {
            format!(
                "Invalid or ambiguous click port {} -> {}.{} in {}",
                self.button_component, receiver, self.handler, src.path
            )
        };
        let button = src
            .component(self.button_component)
            .filter(|b| b.enabled && b.raw_type == "cc.Button" && b.node_index == self.source_node)
            .ok_or_else(fail)?;
        let owner = src
            .component(receiver)
            .filter(|c| c.enabled)
            .ok_or_else(fail)?;
        // Creator resolves the handler by component type on the target node.
        // Refuse duplicate types rather than picking one by array position.
        for c in [button, owner] {
            let node = src.node(c.node_index).ok_or_else(fail)?;
            if node
                .components
                .iter()
                .filter_map(|&i| src.component(i))
                .filter(|other| other.raw_type == c.raw_type)
                .count()
                != 1
            {
                return Err(fail());
            }
        }
        let raw = &src.objects[self.button_component];
        let events = match (raw.get("clickEvents"), raw.get("_clickEvents")) {
            (Some(list), None) | (None, Some(list)) => list.as_array().ok_or_else(fail)?,
            _ => return Err(fail()),
        };
        let [reference] = events.as_slice() else {
            return Err(fail());
        };
        let id = local_index(reference).ok_or_else(fail)?;
        let event = src.objects.get(id).ok_or_else(fail)?;
        let handler = event["handler"].as_str().ok_or_else(fail)?;
        let data = match event.get("customEventData") {
            None => "",
            Some(value) => value.as_str().ok_or_else(fail)?,
        };
        if event["__type__"] != "cc.ClickEvent"
            || local_index(&event["target"]) != Some(owner.node_index)
            || event["_componentId"].as_str() != Some(owner.raw_type.as_str())
            || handler != self.handler
            || handler.trim().is_empty()
            || handler.len() > 256
            || (self.data_field.is_none() && !data.is_empty())
            || data.len() > 64 * 1024
            || data.contains('\0')
        {
            return Err(fail());
        }
        Ok(ResolvedClick {
            node: button.node_index,
            id,
            handler,
            data,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Field {
    name: String,
    target: EntityTarget,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum EntityTarget {
    Source(Target),
    Generated(Control),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Control {
    generated_by: usize,
    key: u16,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SceneField {
    name: String,
    document: String,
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
        details: &mut super::convert::Details,
        buttons: &mut HashSet<usize>,
    ) -> Result<Value, String> {
        let n = self.owner_component;
        let owner = src
            .component(n)
            .filter(|c| c.enabled)
            .ok_or_else(|| format!("Invalid native behaviour owner {n}"))?;
        let field_count = self.entity_fields.len()
            + self.scene_fields.len()
            + self.click_event.as_ref().map_or(0, |event| {
                usize::from(event.data_field.is_some()) + usize::from(event.handler_field.is_some())
            });
        if field_count > 256 {
            return Err("Too many native script fields".into());
        }
        let mut fields = Vec::with_capacity(field_count);
        let mut names = HashSet::new();
        let mut references = serde_json::Map::new();
        for field in &self.entity_fields {
            let name = &field.name;
            if !me_script::is_valid_script_field_name(name) || !names.insert(name) {
                return Err(format!("Invalid or duplicate script field {name}"));
            }
            let id = match &field.target {
                EntityTarget::Source(target) => target.resolve(src, n)?,
                EntityTarget::Generated(ui) => {
                    super::generated_ui::control_id(ui.generated_by, ui.key)?
                }
            };
            if !scene.entities.iter().any(|e| e.stable_id == id) {
                return Err(format!("Missing native entity for field {name}"));
            }
            fields.push(ScriptFieldEntry {
                name: name.clone(),
                value: ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(id)),
            });
            references.insert(name.clone(), json!(id));
        }
        let mut destinations = serde_json::Map::new();
        for field in &self.scene_fields {
            let name = &field.name;
            if !me_script::is_valid_script_field_name(name) || !names.insert(name) {
                return Err(format!("Invalid or duplicate script field {name}"));
            }
            let path = ports.scene_path(&field.document)?;
            destinations.insert(name.clone(), json!({"document":field.document,"path":path}));
            fields.push(ScriptFieldEntry {
                name: name.clone(),
                value: ScriptFieldValue::Str(path),
            });
        }
        let mut click = None;
        let host = if let Some(event) = &self.click_event {
            let resolved = event.resolve(src, n)?;
            for (field, value) in [
                (&event.data_field, resolved.data),
                (&event.handler_field, resolved.handler),
            ] {
                let Some(name) = field else { continue };
                if !me_script::is_valid_script_field_name(name) || !names.insert(name) {
                    return Err(format!("Invalid or duplicate script field {name}"));
                }
                // The value belongs to the button instance, not to the receiver
                // type or script asset shared by other buttons.
                fields.push(ScriptFieldEntry {
                    name: name.clone(),
                    value: ScriptFieldValue::Str(value.to_owned()),
                });
            }
            if !buttons.insert(event.button_component) {
                return Err(format!("Duplicate button port {}", event.button_component));
            }
            let mut binding = json!({"buttonComponent":event.button_component, "sourceNode":resolved.node,
                "event":resolved.id, "handler":resolved.handler, "nativeHook":"onCanvasClick", "dataField":event.data_field});
            if let Some(name) = &event.handler_field {
                binding["handlerField"] = json!(name);
            }
            click = Some(binding);
            details.bind_button(event.button_component);
            resolved.node
        } else {
            owner.node_index
        };
        let record = scene
            .entities
            .iter_mut()
            .find(|e| e.stable_id == entity_id(host))
            .ok_or("Missing native behaviour host")?;
        if click.is_some() && record.ui_button.is_none() {
            return Err("Missing native button for click port".into());
        }
        // Some Creator components add UIOpacity to their own node in onLoad.
        // Allocate its native counterpart at import time without replacing
        // opacity already authored on the source node.
        if self.ensure_canvas_group {
            if record.rect_transform.is_none() {
                return Err("UIOpacity requires a UI behaviour host".into());
            }
            record.ui_canvas_group.get_or_insert_with(Default::default);
        }
        let (path, guid, slot) =
            ports.install_script(project, folder, record, &self.script, self.guid_bytes)?;
        record
            .scripts
            .iter_mut()
            .find(|s| s.slot_id == slot)
            .ok_or("Missing installed script slot")?
            .fields = fields;
        let mut result = json!({"type":"behaviour","ownerComponent":n,"entity":record.stable_id,
            "script":path,"guid":guid.to_string(),"slot":slot,"entityFields":references});
        if self.ensure_canvas_group {
            result["canvasGroup"] = Value::Bool(true);
        }
        if !destinations.is_empty() {
            result["sceneFields"] = Value::Object(destinations);
        }
        if let Some(click) = click {
            result["clickEvent"] = click;
        }
        Ok(result)
    }
}
