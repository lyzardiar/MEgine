//! Shared reference format for native UiImage writes and the desktop packaging list.
#[cfg(not(target_arch = "wasm32"))]
use crate::ScriptRuntimeCommand;
use me_asset::SpriteKey;
use me_base::AssetGuid;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, FromJs, Value};
use std::path::Path;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptImageSprite {
    pub sprite_path: String,
    pub sprite_guid: String,
    #[serde(default)]
    pub sprite_slice_id: u32,
}

impl ScriptImageSprite {
    /// Validate the identity without reading files. Asset lookup belongs to the package builder or renderer.
    pub fn key(&self) -> Result<SpriteKey, &'static str> {
        if !valid_path(&self.sprite_path) {
            return Err("UiImage spritePath must be an image under assets/");
        }
        let id = &self.sprite_guid;
        let guid = matches!(id.len(), 32 | 36).then(|| id.parse::<AssetGuid>().ok()).flatten()
            .filter(|guid| !guid.is_zero() && (id.len() == 32 || id.eq_ignore_ascii_case(&guid.to_string())))
            .ok_or("UiImage spriteGuid must be a nonzero UUID")?;
        Ok(SpriteKey { guid, slice_id: self.sprite_slice_id })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<ScriptRuntimeCommand> {
    if value.is_null() { return Ok(ScriptRuntimeCommand::ImageSprite(None)); }
    let sprite = value.into_object().filter(|object| !object.is_array() && !object.is_function())
        .ok_or_else(|| Exception::throw_type(ctx, "UiImage Sprite must be a reference or null"))?;
    let field = |key| -> rquickjs::Result<String> {
        let value: Value = sprite.get(key)?;
        if !value.is_string() { return Err(Exception::throw_type(ctx, "UiImage spritePath and spriteGuid must be strings")); }
        String::from_js(ctx, value)
    };
    let slice: Value = sprite.get("spriteSliceId")?;
    let slice_id = if slice.is_undefined() { 0 } else {
        let number = slice.as_number().ok_or_else(|| Exception::throw_type(ctx, "UiImage spriteSliceId must be a number"))?;
        if !(0.0..=f64::from(u32::MAX)).contains(&number) || number.fract() != 0.0 {
            return Err(Exception::throw_range(ctx, "UiImage spriteSliceId must be a u32"));
        }
        number as u32
    };
    let reference = ScriptImageSprite { sprite_path: field("spritePath")?, sprite_guid: field("spriteGuid")?, sprite_slice_id: slice_id };
    let key = reference.key().map_err(|error| Exception::throw_type(ctx, error))?;
    Ok(ScriptRuntimeCommand::ImageSprite(Some((key, reference.sprite_path))))
}

fn valid_path(path: &str) -> bool {
    path.len() <= 4096 && path.starts_with("assets/") && !path.contains('\\')
        && !path.chars().any(char::is_control) && !path.split('/').any(|part| part.starts_with('.'))
        && me_project::relative_path(Path::new(path)).is_ok()
        && Path::new(path).extension().and_then(|ext| ext.to_str())
            .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "tga"))
}
