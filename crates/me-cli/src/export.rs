//! Production build target names.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ExportTarget { Windows, WebWasm, AndroidApk }

impl ExportTarget {
    pub(crate) fn parse(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "windows" | "win64" | "native" => Ok(Self::Windows),
            "web" | "web-wasm" | "wasm" => Ok(Self::WebWasm),
            "android-apk" | "android" | "apk" | "android-arm64" => Ok(Self::AndroidApk),
            _ => Err(format!("unsupported target `{name}` (expected: windows, web-wasm, android-apk)")),
        }
    }
}
