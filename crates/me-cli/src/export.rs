//! Production build target names.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ExportTarget { Windows, Linux, MacOs, WebWasm, AndroidApk }

impl ExportTarget {
    pub(crate) fn parse(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "windows" | "win64" | "native" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "macos" => Ok(Self::MacOs),
            "web" | "web-wasm" | "wasm" => Ok(Self::WebWasm),
            "android-apk" | "android" | "apk" | "android-arm64" => Ok(Self::AndroidApk),
            _ => Err(format!("unsupported target `{name}` (expected: windows, linux, macos, web-wasm, android-apk)")),
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows", Self::Linux => "linux", Self::MacOs => "macos", Self::WebWasm => "web-wasm", Self::AndroidApk => "android-apk",
        }
    }
}
