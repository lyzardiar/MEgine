//! Optional editable initial data for nodes normally populated by game code.
//! Values are copied into the native components once, never reapplied on load.
use super::{
    behaviours::Target,
    convert::{Converter, Details},
};
use crate::external_projects::cocos::Scene;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct InitialValue {
    owner_component: usize,
    target: Target,
    value: Property,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Property {
    Active(bool),
    Text(String),
    SpriteFrame(String),
}

pub(super) fn apply(
    values: &[InitialValue],
    converter: &mut Converter<'_>,
    src: &Scene,
    scene: &mut me_scene::SceneAsset,
    details: &mut Details,
) -> Result<Value, String> {
    let mut seen = HashSet::new();
    let mut updates = Vec::with_capacity(values.len());
    for item in values {
        let owner = item.owner_component;
        let id = item.target.resolve(src, owner)?;
        let record = scene
            .entities
            .iter_mut()
            .find(|e| e.stable_id == id)
            .ok_or("Missing native entity for initial data")?;
        if !seen.insert((id, std::mem::discriminant(&item.value))) {
            return Err(format!("Duplicate initial property for native entity {id}"));
        }
        let mut entry = json!({"ownerComponent":owner,"entity":id});
        match &item.value {
            Property::Active(active) => {
                record.active = *active;
                entry["active"] = json!(active);
            }
            Property::Text(text) => {
                if text.len() > 64 * 1024 || text.contains('\0') {
                    return Err("Invalid initial label text".into());
                }
                record
                    .ui_text
                    .as_mut()
                    .ok_or("Expected a native label for initial text")?
                    .text
                    .clone_from(text);
                entry["property"] = json!("UiText.text");
            }
            Property::SpriteFrame(token) => {
                let image = record
                    .ui_image
                    .as_mut()
                    .ok_or("Expected a native image for initial SpriteFrame")?;
                if image.draw_mode != me_base::SpriteDrawMode::Simple
                    || token.is_empty()
                    || token.len() > 256
                {
                    return Err(
                        "Initial SpriteFrame requires a simple native image and a valid UUID"
                            .into(),
                    );
                }
                // Use the same importer/index as a serialized cc.Sprite. Only
                // replace its texture, preserving tint, masks and hit settings.
                let raw = json!({"_spriteFrame":{"__uuid__":token}});
                let sprite = converter.sprites.import(
                    converter.project,
                    &converter.catalog.source,
                    &converter.catalog.assets,
                    &raw,
                )?;
                image.sprite_guid = sprite.sprite_guid;
                image.sprite_path = sprite.sprite_path;
                image.sprite_slice_id = sprite.sprite_slice_id;
                let link = details
                    .nodes
                    .iter_mut()
                    .find(|node| node["entity"] == id)
                    .ok_or("Missing source image mapping")?;
                link["sprite"] = json!(image.sprite_path);
                entry["spriteFrame"] = json!(token);
                entry["sprite"] = json!(image.sprite_path);
            }
        }
        updates.push(entry);
    }
    Ok(json!({"type":"nodeDefaults","nodes":updates}))
}
