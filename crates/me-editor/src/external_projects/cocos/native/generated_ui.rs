//! Materialise UI created by a ported onLoad. These are ordinary authoring
//! records, so hierarchy, script inspection and native builds need no adapter.
use super::super::Scene;
use super::{
    convert::{Converter, blank_record, entity_id},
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
    #[serde(default)]
    replace_setup_pose: bool,
    nodes: Vec<Node>,
}

impl GeneratedUi {
    /// Only an explicitly selected replacement with an authored frame may
    /// suppress attachments. Normal generated controls leave the pose intact.
    pub(super) fn replacement_owner(&self) -> Result<Option<usize>, String> {
        if !self.replace_setup_pose {
            return Ok(None);
        }
        if !self.nodes.iter().any(|node| node.sprite_resource.is_some()) {
            return Err(format!(
                "replaceSetupPose on {} requires a generated spriteResource",
                self.owner_component
            ));
        }
        Ok(Some(self.owner_component))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Node {
    key: u16,
    parent: Option<u16>,
    name: String,
    rect: RectTransform,
    fill: Option<[f32; 4]>,
    // Decode this member at its node so invalid authored references identify the control.
    sprite_frame: Option<Value>,
    // Exact scriptSprites key or sampled scriptSpineClips frame. No path lookup.
    sprite_resource: Option<String>,
    audio_clip: Option<super::audio::Clip>,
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
struct SpriteFrame<'a> {
    uuid: &'a str,
    #[serde(default)]
    preserve_original: bool,
}

impl Node {
    fn image(
        &self,
        converter: &mut Converter<'_>,
        document: &str,
        entry: &mut Value,
    ) -> Result<Option<UiImage>, String> {
        let fail = |reason: &str| {
            let resource = self
                .sprite_frame
                .as_ref()
                .map(|value| {
                    let token = value
                        .get("uuid")
                        .and_then(Value::as_str)
                        .unwrap_or("<missing UUID>");
                    format!(
                        " SpriteFrame {:?}",
                        token.chars().take(256).collect::<String>()
                    )
                })
                .unwrap_or_default();
            format!(
                "Generated UI node '{}' (key {}) in {document}{resource}: {reason}",
                self.name, self.key
            )
        };
        if self.sprite_frame.is_some() && self.sprite_resource.is_some() {
            return Err(fail("choose only one of spriteResource and spriteFrame"));
        }
        let graphic = self.sprite_frame.is_some() || self.sprite_resource.is_some() || self.fill.is_some();
        if self.button && (!graphic || self.script.is_none()) {
            return Err(fail("a button requires fill, spriteFrame or spriteResource and a script"));
        }
        if graphic && self.label.is_some() {
            return Err(fail("a label cannot share a node with fill, spriteFrame or spriteResource"));
        }
        let color = self.fill.unwrap_or([1.0; 4]);
        if color.iter().any(|v| !(0.0..=1.0).contains(v)) {
            return Err(fail("fill channels must be between 0 and 1"));
        }
        if !graphic {
            return Ok(None);
        }
        let image = if let Some(name) = &self.sprite_resource {
            let sprite = converter.script_images.get(name).ok_or_else(|| {
                fail(&format!(
                    "unresolved spriteResource {:?}",
                    name.chars().take(256).collect::<String>()
                ))
            })?;
            let key = sprite.key().map_err(fail)?;
            entry["spriteResource"] = json!({
                "key": name,
                "spriteGuid": sprite.sprite_guid,
                "spritePath": sprite.sprite_path,
                "spriteSliceId": key.slice_id
            });
            UiImage {
                sprite_guid: Some(key.guid),
                sprite_path: sprite.sprite_path.clone(),
                sprite_slice_id: key.slice_id,
                ..Default::default()
            }
        } else if let Some(value) = &self.sprite_frame {
            let frame =
                SpriteFrame::deserialize(value).map_err(|error| fail(&error.to_string()))?;
            if frame.uuid.is_empty()
                || frame.uuid.len() > 256
                || frame
                    .uuid
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(fail("expected a SpriteFrame UUID"));
            }
            let sprite = json!({
                "_spriteFrame": {"__uuid__": frame.uuid},
                "_isTrimmedMode": !frame.preserve_original
            });
            let image = converter
                .sprites
                .import(
                    converter.project,
                    &converter.catalog.source,
                    &converter.catalog.assets,
                    &sprite,
                )
                .map_err(|reason| fail(&reason))?;
            let guid = image
                .sprite_guid
                .ok_or_else(|| fail("imported SpriteFrame has no GUID"))?;
            entry["spriteFrame"] = json!({
                "uuid": frame.uuid,
                "preserveOriginal": frame.preserve_original,
                "spriteGuid": guid.to_string(),
                "spritePath": image.sprite_path,
                "spriteSliceId": image.sprite_slice_id
            });
            image
        } else {
            UiImage::default()
        };
        Ok(Some(UiImage {
            color,
            raycast_target: self.button,
            ..image
        }))
    }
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
        converter: &mut Converter<'_>,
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
            let mut entry = json!({"key":node.key,"name":node.name,"entity":id});
            child.ui_image = node.image(converter, &src.path, &mut entry)?;
            child.ui_text = node.label.clone();
            child.ui_button = node.button.then(UiButton::default);
            if let Some(clip) = &node.audio_clip {
                child.audio_source = Some(ports.audio.attach(clip, converter, &mut entry)?);
            }
            if let Some(script) = &node.script {
                report.push(script.attach(
                    ports,
                    converter.project,
                    folder,
                    &mut child,
                    owner.object_index,
                )?);
            }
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
