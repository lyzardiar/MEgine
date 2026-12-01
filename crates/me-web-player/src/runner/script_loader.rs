use std::sync::Arc;

use js_sys::{Map, Reflect};
use me_platform::Vfs;
use me_script::{VfsScriptSourceLoader, WebJsModules};
use wasm_bindgen::{JsCast, JsValue};

use super::BootFailure;

pub(super) fn load(vfs: Arc<Vfs>, mounted: &[String], prelinked: &JsValue) -> Result<(VfsScriptSourceLoader, WebJsModules), BootFailure> {
    let mut ids = Vec::new();
    let mut modules = WebJsModules::default();
    for path in mounted.iter().filter(|path| path.ends_with(".js") || path.ends_with(".mjs")) {
        let error = |message: String| BootFailure::new("ScriptInitFailed", "scene_restore", message).asset(path);
        let sidecar = format!("{path}.meta");
        if vfs.exists(&sidecar) {
            let bytes = vfs.read_bytes(&sidecar).map_err(|failure| error(failure.to_string()))?;
            let source = std::str::from_utf8(&bytes).map_err(|failure| error(failure.to_string()))?;
            let meta: me_asset::AssetMeta = ron::from_str(source.trim_start_matches('\u{feff}'))
                .map_err(|failure| error(failure.to_string()))?;
            if meta.importer != me_asset::ImporterKind::Script || meta.guid.is_zero() {
                return Err(error(format!("Invalid script identity in {sidecar}")));
            }
            ids.push((meta.guid, path.clone()));
        }
        if prelinked.is_null() || prelinked.is_undefined() { continue; }
        let key = JsValue::from_str(path);
        let namespace = if let Some(map) = prelinked.dyn_ref::<Map>() { map.get(&key) } else {
            Reflect::get(prelinked, &key).map_err(|failure| error(format!("Read prelinked module: {failure:?}")))?
        };
        if namespace.is_undefined() { continue; }
        let bytes = vfs.read_bytes(path).map_err(|failure| error(failure.to_string()))?;
        let fingerprint = *blake3::hash(&bytes).as_bytes();
        modules.insert(path, fingerprint, namespace).map_err(|failure| error(failure.to_string()))?;
    }
    let loader = VfsScriptSourceLoader::new(vfs, ids)
        .map_err(|failure| BootFailure::new("ScriptInitFailed", "scene_restore", failure.to_string()))?;
    Ok((loader, modules))
}
