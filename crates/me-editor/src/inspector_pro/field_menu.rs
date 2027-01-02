//! Universal per-field right-click context menu helpers for the Inspector.

use crate::menu_engine::{MenuEntry, item_ex};
use me_ui::icons::lucide as ic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldContextTarget {
    pub node_id: String,
    pub property_path: String,
    pub current_value: String,
    pub default_value: Option<String>,
    pub editable: bool,
}

/// Map standard Inspector field IDs to canonical Unity-style property paths.
pub fn canonical_property_path(field_id: &str) -> Option<String> {
    let base = field_id.strip_suffix("_Val").unwrap_or(field_id);
    let exact = match base {
        "Scrub_Pos_X" => "transform.localPosition.x",
        "Scrub_Pos_Y" => "transform.localPosition.y",
        "Scrub_Pos_Z" => "transform.localPosition.z",
        "Scrub_Rot_X" => "transform.localEulerAngles.x",
        "Scrub_Rot_Y" => "transform.localEulerAngles.y",
        "Scrub_Rot_Z" => "transform.localEulerAngles.z",
        "Scrub_Scale_X" => "transform.localScale.x",
        "Scrub_Scale_Y" => "transform.localScale.y",
        "Scrub_Scale_Z" => "transform.localScale.z",
        "Slider_CamFov" => "camera.fieldOfView",
        "Slider_CamNear" => "camera.nearClipPlane",
        "Slider_CamFar" => "camera.farClipPlane",
        "Slider_CamOrtho" | "Slider_CamOrthoSize" => "camera.orthographicSize",
        "Slider_DirLightIntensity" => "directionalLight.intensity",
        "Slider_LightIntensity" => "pointLight.intensity",
        "Slider_LightRange" => "pointLight.range",
        "Slider_SpotIntensity" => "spotLight.intensity",
        "Slider_SpotRange" => "spotLight.range",
        "Slider_SpotInner" | "Slider_SpotInnerAngle" => "spotLight.innerSpotAngle",
        "Slider_SpotOuter" | "Slider_SpotOuterAngle" => "spotLight.spotAngle",
        "Slider_SpotShadowBias" => "spotLight.shadowBias",
        "Slider_SpotShadowNear" => "spotLight.shadowNear",
        "Slider_Metallic" => "material.metallic",
        "Slider_Roughness" => "material.roughness",
        "Slider_NormalScale" => "material.normalScale",
        "Slider_AlphaCutoff" => "material.alphaCutoff",
        "Slider_AudioVolume" | "Slider_MultiVolume" => "audioSource.volume",
        "Slider_AudioPitch" | "Slider_MultiPitch" => "audioSource.pitch",
        _ => "",
    };
    if !exact.is_empty() {
        return Some(exact.to_owned());
    }
    if let Some(rest) = base.strip_prefix("CanvasEdit_") {
        if rest == "OrderInLayer" {
            return Some("sprite.orderInLayer".to_owned());
        }
        return (!rest.is_empty()).then(|| format!("canvas.{}", to_camel_case(rest)));
    }
    if let Some(rest) = base.strip_prefix("Slider_") {
        return (!rest.is_empty()).then(|| format!("inspector.{}", to_camel_case(rest)));
    }
    if let Some(rest) = base.strip_prefix("Rect") {
        return (!rest.is_empty()).then(|| format!("rectTransform.{}", to_camel_case(rest)));
    }
    if let Some(rest) = base.strip_prefix("Scrub_") {
        return (!rest.is_empty()).then(|| format!("inspector.{}", to_camel_case(rest)));
    }
    None
}

/// Return sensible Unity-style default strings for standard Inspector fields.
pub fn default_field_value(field_id: &str) -> Option<&'static str> {
    let base = field_id.strip_suffix("_Val").unwrap_or(field_id);
    Some(match base {
        "Scrub_Pos_X" | "Scrub_Pos_Y" | "Scrub_Pos_Z" => "0",
        "Scrub_Rot_X" | "Scrub_Rot_Y" | "Scrub_Rot_Z" => "0",
        "Scrub_Scale_X" | "Scrub_Scale_Y" | "Scrub_Scale_Z" => "1",
        "Slider_CamFov" => "60",
        "Slider_CamNear" => "0.1",
        "Slider_CamFar" => "1000",
        "Slider_CamOrtho" | "Slider_CamOrthoSize" => "5",
        "Slider_DirLightIntensity" => "1",
        "Slider_LightIntensity" => "1",
        "Slider_LightRange" => "10",
        "Slider_SpotIntensity" => "1",
        "Slider_SpotRange" => "10",
        "Slider_SpotInner" | "Slider_SpotInnerAngle" => "30",
        "Slider_SpotOuter" | "Slider_SpotOuterAngle" => "45",
        "Slider_SpotShadowBias" => "0.005",
        "Slider_SpotShadowNear" => "0.2",
        "Slider_Metallic" => "0",
        "Slider_Roughness" => "0.5",
        "Slider_NormalScale" => "1",
        "Slider_AlphaCutoff" => "0.5",
        "Slider_AudioVolume" | "Slider_MultiVolume" => "1",
        "Slider_AudioPitch" | "Slider_MultiPitch" => "1",
        _ => return None,
    })
}

/// Build universal context menu entries for a property field, appending any
/// Prefab override `Apply` / `Revert` entries after a separator.
#[cfg(test)]
pub fn build_field_context_entries(
    target: &FieldContextTarget,
    has_clipboard: bool,
    prefab_entries: Vec<MenuEntry>,
) -> Vec<MenuEntry> {
    build_field_context_entries_with_locate(target, has_clipboard, false, prefab_entries)
}

/// Build universal context menu entries for a property field, optionally prepending
/// `"Locate Asset in Project"` when the field holds a resolvable project asset reference.
pub fn build_field_context_entries_with_locate(
    target: &FieldContextTarget,
    has_clipboard: bool,
    can_locate_asset: bool,
    prefab_entries: Vec<MenuEntry>,
) -> Vec<MenuEntry> {
    let mut entries = Vec::with_capacity(6 + prefab_entries.len());
    if can_locate_asset {
        entries.push(item_ex(
            super::ping::FIELD_CTX_LOCATE_ASSET,
            Some(ic::LOCATE_FIXED),
            "Locate Asset in Project",
            "",
            true,
            false,
        ));
        entries.push(MenuEntry::Separator);
    }
    entries.extend([
        item_ex("FieldMenu_CopyValue", Some(ic::COPY), "Copy Value", "", true, false),
        item_ex(
            "FieldMenu_PasteValue",
            Some(ic::CLIPBOARD),
            "Paste Value",
            "",
            target.editable && has_clipboard,
            false,
        ),
        item_ex(
            "FieldMenu_ResetDefault",
            Some(ic::ROTATE_CCW),
            "Reset to Default",
            "",
            target.editable && target.default_value.is_some(),
            false,
        ),
        item_ex(
            "FieldMenu_CopyPath",
            Some(ic::LINK),
            "Copy Property Path",
            "",
            !target.property_path.is_empty(),
            false,
        ),
    ]);
    if !prefab_entries.is_empty() {
        entries.push(MenuEntry::Separator);
        entries.extend(prefab_entries);
    }
    entries
}

fn to_camel_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap_next = false;
    for ch in s.chars() {
        if ch == '_' || ch == '-' || ch == ' ' {
            cap_next = !out.is_empty();
            continue;
        }
        if out.is_empty() {
            out.push(ch.to_ascii_lowercase());
            cap_next = false;
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_path_and_default_mapping() {
        assert_eq!(canonical_property_path("Scrub_Pos_X").as_deref(), Some("transform.localPosition.x"));
        assert_eq!(canonical_property_path("Scrub_Rot_Y").as_deref(), Some("transform.localEulerAngles.y"));
        assert_eq!(canonical_property_path("Scrub_Scale_Z").as_deref(), Some("transform.localScale.z"));
        assert_eq!(canonical_property_path("Slider_CamFov").as_deref(), Some("camera.fieldOfView"));
        assert_eq!(canonical_property_path("Slider_DirLightIntensity").as_deref(), Some("directionalLight.intensity"));
        assert_eq!(canonical_property_path("Slider_LightIntensity").as_deref(), Some("pointLight.intensity"));
        assert_eq!(canonical_property_path("Slider_LightRange").as_deref(), Some("pointLight.range"));
        assert_eq!(canonical_property_path("Slider_LightRange_Val").as_deref(), Some("pointLight.range"));
        assert_eq!(canonical_property_path("Slider_CamOrtho").as_deref(), Some("camera.orthographicSize"));
        assert_eq!(canonical_property_path("Slider_CamOrtho_Val").as_deref(), Some("camera.orthographicSize"));
        assert_eq!(canonical_property_path("Slider_SpotInnerAngle_Val").as_deref(), Some("spotLight.innerSpotAngle"));
        assert_eq!(canonical_property_path("Slider_SpotOuterAngle").as_deref(), Some("spotLight.spotAngle"));
        assert_eq!(canonical_property_path("Slider_MultiVolume_Val").as_deref(), Some("audioSource.volume"));
        assert_eq!(canonical_property_path("Slider_MultiPitch_Val").as_deref(), Some("audioSource.pitch"));
        assert_eq!(canonical_property_path("CanvasEdit_OrderInLayer").as_deref(), Some("sprite.orderInLayer"));
        assert_eq!(canonical_property_path("CanvasEdit_UiFontSize").as_deref(), Some("canvas.uiFontSize"));
        assert_eq!(canonical_property_path("Slider_CustomPower_Val").as_deref(), Some("inspector.customPower"));
        assert_eq!(canonical_property_path("RectAnchoredPos").as_deref(), Some("rectTransform.anchoredPos"));
        assert_eq!(canonical_property_path("UnrelatedButton"), None);

        assert_eq!(default_field_value("Scrub_Pos_X"), Some("0"));
        assert_eq!(default_field_value("Scrub_Scale_Y"), Some("1"));
        assert_eq!(default_field_value("Slider_CamFov"), Some("60"));
        assert_eq!(default_field_value("Slider_CamFov_Val"), Some("60"));
        assert_eq!(default_field_value("Slider_CamOrtho_Val"), Some("5"));
        assert_eq!(default_field_value("Slider_SpotInnerAngle_Val"), Some("30"));
        assert_eq!(default_field_value("Slider_SpotOuterAngle_Val"), Some("45"));
        assert_eq!(default_field_value("Slider_MultiVolume_Val"), Some("1"));
        assert_eq!(default_field_value("Slider_MultiPitch_Val"), Some("1"));
        assert_eq!(default_field_value("Slider_CamNear"), Some("0.1"));
        assert_eq!(default_field_value("Slider_CamFar"), Some("1000"));
        assert_eq!(default_field_value("Slider_LightIntensity"), Some("1"));
        assert_eq!(default_field_value("Unknown"), None);
    }

    #[test]
    fn context_entries_respect_flags_and_append_prefab_entries() {
        let target = FieldContextTarget {
            node_id: "Scrub_Scale_X".into(),
            property_path: "transform.localScale.x".into(),
            current_value: "2".into(),
            default_value: Some("1".into()),
            editable: true,
        };
        let prefab = vec![item_ex("Prefab_RevertField", None, "Revert", "", true, false)];
        let entries = build_field_context_entries(&target, true, prefab);
        assert_eq!(entries.len(), 6);
        assert!(matches!(entries[4], MenuEntry::Separator));
        let ids: Vec<&str> = entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(ids, vec![
            "FieldMenu_CopyValue",
            "FieldMenu_PasteValue",
            "FieldMenu_ResetDefault",
            "FieldMenu_CopyPath",
            "Prefab_RevertField",
        ]);

        let readonly = FieldContextTarget { editable: false, default_value: None, ..target };
        let ro_entries = build_field_context_entries(&readonly, true, Vec::new());
        assert_eq!(ro_entries.len(), 4);
        assert!(matches!(&ro_entries[1], MenuEntry::Item { enabled: false, .. }));
        assert!(matches!(&ro_entries[2], MenuEntry::Item { enabled: false, .. }));
    }
}
