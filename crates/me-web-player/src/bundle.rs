//! Validated Web Player manifest and single-publication VFS mount.

mod error;
use me_project::web_bundle::manifest;
#[cfg(test)]
mod tests;

pub use error::{BundleError, BundleErrorDetail};
pub use manifest::{WebFileEntry, WebManifest, WebSceneEntry};

use manifest::{canonical_path, valid_hash};
use me_platform::{MemoryMount, VfsMount};
use std::sync::Arc;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub struct WebBundleBuilder {
    manifest: WebManifest,
    mount: MemoryMount,
    failure: Option<BundleError>,
}

/// Contains the startup closure and receives later verified files on the same mount.
pub struct WebBundle {
    manifest: WebManifest,
    mount: Arc<MemoryMount>,
}

impl WebBundleBuilder {
    pub fn new(manifest_json: &str) -> Result<Self, BundleError> {
        let manifest = WebManifest::checked(serde_json::from_str(manifest_json)).map_err(|error| BundleError::manifest(error.path.as_deref(), error.message))?;
        Ok(Self { manifest, mount: MemoryMount::new(), failure: None })
    }

    pub fn stage_file(&mut self, path: &str, bytes: Vec<u8>, expected_bytes: u64, blake3: &str) -> Result<(), BundleError> {
        self.stage(path, bytes, Some(expected_bytes), blake3)
    }

    fn stage(&mut self, path: &str, bytes: Vec<u8>, expected_bytes: Option<u64>, blake3: &str) -> Result<(), BundleError> {
        self.stage_bytes(path, |file| verify_and_share(file, bytes, expected_bytes, blake3))
    }

    fn stage_bytes(&mut self, path: &str, prepare: impl FnOnce(&WebFileEntry) -> Result<Arc<[u8]>, BundleError>) -> Result<(), BundleError> {
        if let Some(error) = &self.failure { return Err(error.clone()); }
        let result = (|| {
            let file = vfs_entry(&self.manifest, path)?;
            if self.mount.exists(path) { return Err(BundleError::integrity(Some(path), "file was already staged")); }
            insert(&self.mount, path, prepare(file)?)
        })();
        if let Err(error) = &result {
            self.mount = MemoryMount::new();
            self.failure = Some(error.clone());
        }
        result
    }

    /// Consumes the private staging area. No mount escapes on failure.
    pub fn finish(self) -> Result<WebBundle, BundleError> {
        if let Some(error) = self.failure { return Err(error); }
        if let Some(file) = self.manifest.files.iter().find(|file| file.required && file.vfs && !self.mount.exists(&file.path)) {
            return Err(BundleError::missing(&file.path, "required VFS file was not staged"));
        }
        Ok(WebBundle { manifest: self.manifest, mount: Arc::new(self.mount) })
    }
}

impl WebBundle {
    pub fn manifest(&self) -> &WebManifest { &self.manifest }

    pub fn mount(&self) -> &Arc<MemoryMount> { &self.mount }

    pub fn verify_and_mount_deferred_file(&self, path: &str, bytes: Vec<u8>, expected_bytes: u64, blake3: &str) -> Result<(), BundleError> {
        self.mount_deferred_bytes(path, |file| verify_and_share(file, bytes, Some(expected_bytes), blake3))
    }

    fn mount_deferred_bytes(&self, path: &str, prepare: impl FnOnce(&WebFileEntry) -> Result<Arc<[u8]>, BundleError>) -> Result<(), BundleError> {
        let file = vfs_entry(&self.manifest, path)?;
        if file.required { return Err(BundleError::integrity(Some(path), "required files are immutable after startup")); }
        insert(&self.mount, path, prepare(file)?)
    }
}

fn vfs_entry<'a>(manifest: &'a WebManifest, path: &str) -> Result<&'a WebFileEntry, BundleError> {
    if !canonical_path(path) { return Err(BundleError::integrity(Some(path), "file path is not canonical")); }
    let file = manifest.file(path).ok_or_else(|| BundleError::missing(path, "file is absent from the validated manifest"))?;
    if !file.vfs { return Err(BundleError::integrity(Some(path), "host execution module cannot be staged in the VFS")); }
    Ok(file)
}

fn insert(mount: &MemoryMount, path: &str, bytes: Arc<[u8]>) -> Result<(), BundleError> {
    mount.insert_shared(path, bytes).map_err(|error| BundleError::integrity(Some(path), error.to_string()))
}

fn verify_and_share(file: &WebFileEntry, bytes: impl AsRef<[u8]> + Into<Arc<[u8]>>, claimed_bytes: Option<u64>, claimed_hash: &str) -> Result<Arc<[u8]>, BundleError> {
    let actual_bytes = bytes.as_ref().len() as u64;
    let actual_hash = blake3::hash(bytes.as_ref()).to_hex();
    let message = if actual_bytes != file.bytes { "file byte count differs from the manifest" }
        else if actual_hash.as_str() != file.blake3 { "file BLAKE3 differs from the manifest" }
        else if claimed_bytes.is_none() { "expectedBytes must be a nonnegative safe integer" }
        else if claimed_bytes != Some(file.bytes) || claimed_hash != file.blake3 { "host arguments differ from the validated manifest" }
        else { return Ok(bytes.into()); };
    Err(payload_error(file, message, actual_bytes, Some(actual_hash.to_string())))
}

fn payload_error(file: &WebFileEntry, message: &str, actual_bytes: u64, actual_hash: Option<String>) -> BundleError {
    let mut error = BundleError::integrity(Some(&file.path), message);
    error.error_detail.expected_bytes = Some(file.bytes);
    error.error_detail.actual_bytes = Some(actual_bytes);
    error.error_detail.expected_hash = Some(file.blake3.clone());
    error.error_detail.actual_hash = actual_hash;
    error
}

/// Verify raw host module bytes. The caller supplies the manifest entry and attaches its URL/path.
pub fn verify_raw_blake3(bytes: &[u8], expected_hash: &str) -> Result<(), BundleError> {
    let actual = blake3::hash(bytes).to_hex();
    if valid_hash(expected_hash) && actual.as_str() == expected_hash { return Ok(()); }
    let mut error = BundleError::integrity(None, "raw BLAKE3 differs from the manifest");
    error.error_detail.expected_hash = Some(expected_hash.to_owned());
    error.error_detail.actual_hash = Some(actual.to_string());
    Err(error)
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use js_sys::{Function, Object, Reflect, Symbol, Uint8Array};
    use wasm_bindgen::{JsCast, prelude::*};

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(catch, js_namespace = ["Uint8Array", "prototype", "set"], js_name = call)]
        fn copy_into_wasm(target: &mut [u8], source: &Uint8Array) -> Result<(), JsValue>;
    }

    thread_local! {
        static TYPED_ARRAY_GETTERS: Option<(Function, Function)> = {
            let prototype = Object::get_prototype_of(&Object::get_prototype_of(&Uint8Array::new_with_length(0)));
            let getter = |key: &JsValue| Reflect::get(&Object::get_own_property_descriptor(&prototype, key), &JsValue::from_str("get")).ok()?.dyn_into().ok();
            getter(&Symbol::to_string_tag()).zip(getter(&JsValue::from_str("length")))
        };
    }

    fn copy_payload(file: &WebFileEntry, source: &Uint8Array) -> Result<Arc<[u8]>, BundleError> {
        // Use intrinsic getters, which ignore properties shadowed on the input.
        let length = TYPED_ARRAY_GETTERS.with(|getters| {
            let (kind, length) = getters.as_ref()?;
            if kind.call0(source).ok()?.as_string()?.as_str() != "Uint8Array" { return None; }
            length.call0(source).ok()?.as_f64()
        }).ok_or_else(|| BundleError::integrity(Some(&file.path), "payload must be a Uint8Array"))? as u64;
        if length != file.bytes { return Err(payload_error(file, "file byte count differs from the manifest", length, None)); }
        // Leave room for the Arc counters and alignment within Rust's allocation limit.
        if length > (isize::MAX as usize - 4 * size_of::<usize>()) as u64 {
            return Err(payload_error(file, "file exceeds the Wasm allocation limit", length, None));
        }
        // A TrustedLen iterator collects directly into the final, initialized Arc slice.
        let mut bytes: Arc<[u8]> = std::iter::repeat_n(0, length as usize).collect();
        copy_into_wasm(Arc::get_mut(&mut bytes).expect("new Arc has one owner"), source)
            .map_err(|_| payload_error(file, "could not copy the Uint8Array payload", length, None))?;
        Ok(bytes)
    }

    impl WebBundle {
        pub(crate) fn verify_and_mount_deferred_js(&self, path: &str, bytes: &Uint8Array, expected_bytes: u64, blake3: &str) -> Result<(), BundleError> {
            self.mount_deferred_bytes(path, |file| verify_and_share(file, copy_payload(file, bytes)?, Some(expected_bytes), blake3))
        }
    }

    #[wasm_bindgen]
    impl WebBundleBuilder {
        #[wasm_bindgen(constructor)]
        pub fn js_new(manifest_json: &str) -> Result<WebBundleBuilder, JsValue> { Self::new(manifest_json).map_err(Into::into) }

        #[wasm_bindgen(js_name = stage_file)]
        pub fn js_stage_file(&mut self, path: &str, bytes: Uint8Array, expected_bytes: f64, blake3: &str) -> Result<(), JsValue> {
            let count = (expected_bytes >= 0.0 && expected_bytes <= manifest::MAX_JS_INTEGER as f64 && expected_bytes.fract() == 0.0)
                .then_some(expected_bytes as u64);
            self.stage_bytes(path, |file| verify_and_share(file, copy_payload(file, &bytes)?, count, blake3)).map_err(Into::into)
        }
    }

    #[wasm_bindgen(js_name = verify_raw_blake3)]
    pub fn verify_raw_blake3_js(bytes: &[u8], expected_hash: &str) -> Result<(), JsValue> {
        verify_raw_blake3(bytes, expected_hash).map_err(Into::into)
    }
}
