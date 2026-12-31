//! Permission names shared by Android export and the packaged player.

use std::collections::BTreeSet;

pub const ANDROID_SETTINGS_PATH: &str = "ProjectSettings/AndroidSettings.ron";

/// Android permission names use fully qualified Java-style identifiers.
pub fn validate_android_permissions(permissions: &[String]) -> Result<(), String> {
    let mut unique = BTreeSet::new();
    for name in permissions {
        if name.len() > 255 || !name.contains('.') || !name.split('.').all(|part| {
            part.bytes().next().is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
                && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        }) {
            return Err(format!("invalid Android permission name {name:?}"));
        }
        if !unique.insert(name) {
            return Err(format!("duplicate Android permission {name:?}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_permissions_validate_platform_and_custom_names() {
        let validate = |names: &[&str]| validate_android_permissions(&names.iter().map(|name| (*name).into()).collect::<Vec<_>>());
        assert!(validate(&[]).is_ok());
        assert!(validate(&["android.permission.CAMERA", "com.example.permission.Use_Sensor2"]).is_ok());
        for name in ["CAMERA", "android..CAMERA", ".", "android.123", " android.CAMERA", "android.\"/>"] {
            assert!(validate(&[name]).is_err(), "{name}");
        }
        assert!(validate(&["android.permission.CAMERA", "android.permission.CAMERA"]).is_err());
    }
}
