use serde::Serialize;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BundleError {
    pub error_code: &'static str,
    pub boot_stage: &'static str,
    pub failed_asset: Option<String>,
    pub message: String,
    pub error_detail: BundleErrorDetail,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BundleErrorDetail {
    pub asset_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_bytes: Option<u64>,
}

impl BundleError {
    fn new(code: &'static str, stage: &'static str, path: Option<&str>, message: impl Into<String>) -> Self {
        let failed_asset = path.map(str::to_owned);
        let error_detail = BundleErrorDetail { asset_path: failed_asset.clone(), ..Default::default() };
        Self { error_code: code, boot_stage: stage, failed_asset, message: message.into(), error_detail }
    }

    pub(super) fn manifest(path: Option<&str>, message: impl Into<String>) -> Self {
        Self::new("ManifestFetchFailed", "manifest_fetch", path, message)
    }

    pub(super) fn missing(path: &str, message: impl Into<String>) -> Self {
        Self::new("AssetMissing", "asset_preload", Some(path), message)
    }

    pub(super) fn integrity(path: Option<&str>, message: impl Into<String>) -> Self {
        Self::new("AssetIntegrityMismatch", "asset_preload", path, message)
    }
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.error_code)?;
        if let Some(path) = &self.failed_asset { write!(f, " [{path}]")?; }
        write!(f, ": {}", self.message)
    }
}

impl std::error::Error for BundleError {}

#[cfg(target_arch = "wasm32")]
impl From<BundleError> for wasm_bindgen::JsValue {
    fn from(error: BundleError) -> Self {
        let exception: js_sys::Object = js_sys::Error::new(&error.message).into();
        let data: js_sys::Object = js_sys::JSON::parse(&serde_json::to_string(&error).expect("bundle diagnostics serialize"))
            .expect("bundle diagnostics are JSON").into();
        js_sys::Object::assign(&exception, &data).into()
    }
}
