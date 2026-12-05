use me_ecs::{Entity, Resource};
use me_asset::RenderTextureRef;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum RenderTextureIdentifier {
    Name(String),
    Asset(RenderTextureRef),
    Entity(Entity),
}

#[derive(Resource, Default)]
pub struct RenderTextureResizes(pub Vec<(RenderTextureIdentifier, [u32; 2])>);

#[derive(Resource, Clone, Default, PartialEq)]
pub struct RenderTextureSizes {
    pub identifiers: HashMap<String, [u32; 2]>,
    pub entities: HashMap<Entity, [u32; 2]>,
}

impl RenderTextureSizes {
    pub(crate) fn get(&self, target: &RenderTextureIdentifier) -> Option<[u32; 2]> {
        let name = |name: &str| self.identifiers.get(name.trim().replace('\\', "/").as_str()).copied();
        match target {
            RenderTextureIdentifier::Name(value) => name(value),
            RenderTextureIdentifier::Asset(reference) => match reference.guid.filter(|guid| !guid.is_zero()) {
                Some(guid) => name(&guid.to_string()),
                None => name(&reference.path),
            },
            RenderTextureIdentifier::Entity(entity) => self.entities.get(entity).copied(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_identifier<'js>(ctx: &rquickjs::Ctx<'js>, value: rquickjs::Value<'js>) -> rquickjs::Result<RenderTextureIdentifier> {
    use rquickjs::{Exception, FromJs, Value};
    if value.is_string() { return String::from_js(ctx, value).map(RenderTextureIdentifier::Name); }
    let object = value.as_object().ok_or_else(|| Exception::throw_type(ctx, "expected a render texture name, asset or entity"))?;
    if !object.get::<_, Value>("lo")?.is_undefined() { return crate::joints_3d_host::entity_ref(ctx, value).map(RenderTextureIdentifier::Entity); }
    let guid = object.get::<_, Option<String>>("guid")?.map(|guid| guid.parse()).transpose().map_err(|_| Exception::throw_type(ctx, "invalid render texture GUID"))?;
    Ok(RenderTextureIdentifier::Asset(RenderTextureRef { guid, path: object.get("path")? }))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web_identifier(value: &wasm_bindgen::JsValue) -> crate::web_value::JsResult<RenderTextureIdentifier> {
    use crate::web_value::{get, parse_entity, string, type_error};
    if let Some(name) = value.as_string() { return Ok(RenderTextureIdentifier::Name(name)); }
    if !value.is_object() { return Err(type_error("expected a render texture name, asset or entity")); }
    if !get(value, "lo")?.is_undefined() {
        return parse_entity(value, None)?.map(RenderTextureIdentifier::Entity).ok_or_else(|| type_error("invalid render texture entity"));
    }
    let guid = get(value, "guid")?;
    let guid = if guid.is_null() || guid.is_undefined() { None } else { Some(string(&guid)?.parse().map_err(|_| type_error("invalid render texture GUID"))?) };
    Ok(RenderTextureIdentifier::Asset(RenderTextureRef { guid, path: string(&get(value, "path")?)? }))
}

pub(crate) fn dimension(value: Option<f64>) -> Option<u32> {
    value.filter(|number| {
        (f64::from(me_asset::render_texture::MIN_RENDER_TEXTURE_DIM)..=f64::from(me_asset::render_texture::MAX_RENDER_TEXTURE_DIM)).contains(number)
            && number.fract() == 0.0
    }).map(|number| number as u32)
}
