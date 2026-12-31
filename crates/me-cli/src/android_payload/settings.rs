use crate::{font_pack::regular_source, web_build::WebBuildError as BuildError};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub(super) use me_project::android_permissions::ANDROID_SETTINGS_PATH as SETTINGS_PATH;
const PACKAGE_HINT: &str = "Use a lowercase Android applicationId like com.company.gamename (at least two segments).";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(crate) enum Orientation { #[default] Landscape, Portrait, AutoRotate }
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
enum BackBehavior { #[default] MoveTaskToBack, ExitApplication, Disabled }

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    schema_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) package_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) app_label: Option<String>,
    pub(crate) version_code: u32,
    pub(crate) version_name: String,
    pub(crate) screen_orientation: Orientation,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) permissions: Vec<String>,
    back_behavior: BackBehavior,
}

impl Default for Settings {
    fn default() -> Self {
        Self { schema_version: 1, package_id: None, app_label: None, version_code: 1, version_name: "0.1.0".into(),
            screen_orientation: Orientation::default(), permissions: Vec::new(), back_behavior: BackBehavior::default() }
    }
}

impl Settings {
    pub(super) fn load(root: &Path) -> Result<Self, BuildError> {
        let invalid = |error: String| BuildError::new(3, "InvalidAndroidSettings", error, "Fix or remove ProjectSettings/AndroidSettings.ron and rebuild.");
        let Some(path) = regular_source(root, Path::new(SETTINGS_PATH)).map_err(invalid)? else { return Ok(Self::default()); };
        let text = fs::read_to_string(path).map_err(|error| invalid(error.to_string()))?;
        let mut settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| invalid(error.to_string()))?;
        if settings.schema_version != 1 || settings.version_code == 0 {
            return Err(invalid("expected schema_version 1 and a positive version_code".into()));
        }
        if settings.package_id.as_deref() == Some("") { settings.package_id = None; }
        if let Some(id) = &settings.package_id { validate_package(id, 3)?; }
        me_project::android_permissions::validate_android_permissions(&settings.permissions).map_err(invalid)?;
        Ok(settings)
    }
}

pub(crate) fn validate_package(id: &str, exit: i32) -> Result<(), BuildError> {
    if !(3..=150).contains(&id.len()) || !id.contains('.') || id.split('.').any(|part| {
        !part.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            || !part.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_') || reserved(part)
    }) {
        return Err(BuildError::new(exit, "InvalidAndroidPackageId", format!("invalid Android applicationId {id:?}"), PACKAGE_HINT));
    }
    Ok(())
}

pub(super) fn slug(name: &str) -> String {
    let mut result = String::new();
    let mut separator = false;
    for byte in name.trim().bytes() {
        if byte.is_ascii_alphanumeric() {
            if separator && !result.is_empty() { result.push('_'); }
            result.push(byte.to_ascii_lowercase() as char);
            separator = false;
        } else { separator = true; }
    }
    if result.is_empty() { result = format!("app_{}", &blake3::hash(name.as_bytes()).to_hex()[..8]); }
    if result.as_bytes()[0].is_ascii_digit() { result.insert_str(0, "app_"); }
    if reserved(&result) { result.push_str("_app"); }
    result.truncate(64);
    result.trim_end_matches('_').to_owned()
}

fn reserved(part: &str) -> bool {
    matches!(part, "abstract" | "assert" | "boolean" | "break" | "byte" | "case" | "catch" | "char" | "class" | "const" |
        "continue" | "default" | "do" | "double" | "else" | "enum" | "extends" | "final" | "finally" | "float" | "for" | "goto" |
        "if" | "implements" | "import" | "instanceof" | "int" | "interface" | "long" | "native" | "new" | "package" | "private" |
        "protected" | "public" | "return" | "short" | "static" | "strictfp" | "super" | "switch" | "synchronized" | "this" |
        "throw" | "throws" | "transient" | "try" | "void" | "volatile" | "while" | "true" | "false" | "null")
}
