//! Map authored values to components shared by the editor, scene serializer and Player.
use super::super::{Node, Scene};
use me_scene::{
    ContentFitMode, ContentSizeFitter, EntityRecord, RectMask2D, RectTransform, UiButton, UiMask,
    UiOutline, UiShadow, UiText, UiTextAlignH, UiTextAlignV, UiTextAutoSize, UiTextOverflow,
};
use serde_json::Value;

pub(super) fn number(v: &Value, fallback: f32) -> f32 {
    v.as_f64()
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .unwrap_or(fallback)
}

pub(super) fn color(value: &Value) -> [f32; 4] {
    ["r", "g", "b", "a"].map(|k| number(&value[k], 255.0).clamp(0.0, 255.0) / 255.0)
}

pub(super) fn component<'a>(scene: &'a Scene, node: &Node, kind: &str) -> Option<&'a Value> {
    node.components.iter().find_map(|&index| {
        let c = scene.component(index)?;
        (c.enabled && c.raw_type == kind).then(|| &scene.objects[index])
    })
}

pub(super) fn rect(scene: &Scene, node: &Node, parent_pivot: [f32; 2]) -> RectTransform {
    let transform = component(scene, node, "cc.UITransform").unwrap_or(&Value::Null);
    let size = &transform["_contentSize"];
    let anchor = &transform["_anchorPoint"];
    let q = glam::Quat::from_array(node.rotation);
    let angle = if q.is_finite() && q.length_squared() > 0.0 {
        q.normalize().to_euler(glam::EulerRot::ZYX).0.to_degrees()
    } else {
        0.0
    };
    // Cocos local coordinates originate at the parent pivot. Canvas Y is also up.
    RectTransform {
        anchor_min: parent_pivot,
        anchor_max: parent_pivot,
        pivot: ["x", "y"].map(|key| number(&anchor[key], 0.5)),
        anchored_position: [node.position[0], node.position[1]],
        size_delta: ["width", "height"].map(|key| number(&size[key], 0.0)),
        rotation_degrees: angle,
    }
}

pub(super) fn label(record: &mut EntityRecord, raw: &Value, rich: bool) {
    let font_size = number(&raw["_fontSize"], 24.0).clamp(1.0, 1024.0);
    let overflow = raw["_overflow"].as_u64().unwrap_or_default();
    let text = raw["_string"].as_str().unwrap_or_default().to_owned();
    record.ui_text = Some(UiText {
        text,
        font_size,
        color: color(&raw[if rich { "_fontColor" } else { "_color" }]),
        line_height_scale: (number(&raw["_lineHeight"], font_size) / font_size).clamp(0.25, 8.0),
        h_align: match raw["_horizontalAlign"].as_u64() {
            Some(1) => UiTextAlignH::Center,
            Some(2) => UiTextAlignH::Right,
            _ => UiTextAlignH::Left,
        },
        v_align: match raw["_verticalAlign"].as_u64() {
            Some(1) => UiTextAlignV::Middle,
            Some(2) => UiTextAlignV::Bottom,
            _ => UiTextAlignV::Top,
        },
        wrap: rich || (overflow != 0 && raw["_enableWrapText"].as_bool().unwrap_or(true)),
        rich_text: rich,
        underline: raw["_isUnderline"].as_bool().unwrap_or(false),
        auto_size: UiTextAutoSize {
            enabled: overflow == 2,
            min: font_size.min(8.0),
            max: font_size,
        },
        ..Default::default()
    });
    // NONE and RESIZE_HEIGHT store the size computed for the last string.
    // Keep sizing live after a text edit or a script update. The RectTransform
    // pivot anchors the new box even for a left-aligned label with a centred pivot.
    if !rich && matches!(raw["_overflow"].as_u64(), Some(0 | 3)) {
        record.content_size_fitter = Some(ContentSizeFitter {
            horizontal_fit: if overflow == 0 {
                ContentFitMode::PreferredSize
            } else {
                ContentFitMode::Unconstrained
            },
            vertical_fit: ContentFitMode::PreferredSize,
            ..Default::default()
        });
    }
    if overflow == 1 {
        record.ui_text_overflow = Some(UiTextOverflow::Clip);
    }
    if raw["_enableOutline"] == true {
        record.ui_outline = Some(UiOutline {
            color: color(&raw["_outlineColor"]),
            width: number(&raw["_outlineWidth"], 1.0).clamp(0.0, 16.0),
            ..Default::default()
        });
    }
    if raw["_enableShadow"] == true {
        let offset = &raw["_shadowOffset"];
        let shadow = UiShadow {
            color: color(&raw["_shadowColor"]),
            offset: [number(&offset["x"], 0.0), -number(&offset["y"], 0.0)],
            ..Default::default()
        };
        if shadow.is_valid() {
            record.ui_shadow = Some(shadow);
        }
    }
}

#[cfg(test)]
#[test]
fn native_label_live_size_respects_wrap_mode_and_preserves_alignment() {
    use ContentFitMode::{PreferredSize as Fit, Unconstrained as Free};
    for (mode, rich, expected) in [
        (0, false, Some([Fit, Fit])),
        (3, false, Some([Free, Fit])),
        (0, true, None),
        (1, false, None),
        (2, false, None),
    ] {
        let mut record = super::convert::blank_record();
        record.rect_transform = Some(RectTransform::default());
        label(
            &mut record,
            &serde_json::json!({"_overflow":mode,"_string":"队长","_horizontalAlign":0}),
            rich,
        );
        assert_eq!(
            record.content_size_fitter.map(ContentSizeFitter::modes),
            expected
        );
        let text = record.ui_text.unwrap();
        assert_eq!(text.h_align, UiTextAlignH::Left);
        assert_eq!(text.wrap, rich || mode != 0);
    }
}

pub(super) fn mask(record: &mut EntityRecord, raw: &Value) -> Result<(), &'static str> {
    if raw["_inverted"] == true {
        return Err("Inverted masks need a native equivalent");
    }
    match raw["_type"].as_u64().unwrap_or_default() {
        0 => record.ui_rect_mask_2d = Some(RectMask2D::default()),
        3 if record.ui_image.is_some() => {
            record.ui_mask = Some(UiMask {
                enabled: true,
                show_mask_graphic: false,
                alpha_cutoff: number(&raw["_alphaThreshold"], 0.1).clamp(0.0, 1.0),
            })
        }
        3 => return Err("Stencil sprite could not be resolved"),
        _ => return Err("Non-rectangular graphics mask requires conversion"),
    }
    Ok(())
}

pub(super) fn button(record: &mut EntityRecord, raw: &Value) {
    let mut b = UiButton {
        interactable: raw["_interactable"].as_bool().unwrap_or(true),
        ..Default::default()
    };
    if raw["_transition"] == 1 {
        b.normal_color = color(&raw["_normalColor"]);
        b.hovered_color = color(&raw["_hoverColor"]);
        b.pressed_color = color(&raw["_pressedColor"]);
        b.disabled_color = color(&raw["_disabledColor"]);
    }
    // Creator buttons can target graphics on their children. Canvas hit testing
    // needs a graphic on the owner even if those children are animated or hidden.
    if record.ui_image.is_none() && record.ui_text.is_none() {
        record.ui_image = Some(me_scene::UiImage {
            color: [1.0, 1.0, 1.0, 0.0],
            ..Default::default()
        });
    }
    if let Some(image) = &mut record.ui_image {
        image.raycast_target = true;
    }
    if let Some(text) = &mut record.ui_text {
        text.raycast_target = true;
    }
    record.ui_button = Some(b);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn button_with_art_on_children_gets_an_invisible_hit_area() {
        let mut record = super::super::convert::blank_record();
        button(&mut record, &json!({"_interactable":false}));
        let hit = record.ui_image.as_ref().unwrap();
        assert!(hit.raycast_target && hit.alpha_hit_threshold.is_none());
        assert_eq!(hit.color[3], 0.);
        assert!(hit.sprite_path.is_empty() && hit.sprite_guid.is_none());
        assert!(!record.ui_button.as_ref().unwrap().interactable);
    }

    #[test]
    fn button_keeps_authored_graphics_and_text_only_buttons() {
        let mut record = super::super::convert::blank_record();
        label(&mut record, &json!({"_string":"下一章"}), false);
        button(&mut record, &json!({}));
        assert!(record.ui_image.is_none());
        assert!(record.ui_text.as_ref().unwrap().raycast_target);
        let mut record = super::super::convert::blank_record();
        let tint = [0.1, 0.2, 0.3, 0.6];
        record.ui_image = Some(me_scene::UiImage {
            color: tint,
            raycast_target: false,
            ..Default::default()
        });
        button(&mut record, &json!({}));
        let image = record.ui_image.as_ref().unwrap();
        assert!(image.raycast_target);
        assert_eq!(image.color, tint);
    }

    #[test]
    fn native_label_and_mask_have_editable_components() {
        let mut record = super::super::convert::blank_record();
        label(
            &mut record,
            &json!({"_string":"云端","_horizontalAlign":1,"_verticalAlign":2,"_fontSize":20,"_lineHeight":32,"_color":{"b":0,"a":128},"_enableOutline":true,"_outlineWidth":3,"_enableShadow":true,"_shadowOffset":{"x":2,"y":-4}}),
            false,
        );
        let t = record.ui_text.as_ref().unwrap();
        assert_eq!(t.text, "云端");
        assert_eq!(t.color, [1.0, 1.0, 0.0, 128.0 / 255.0]);
        assert_eq!(t.h_align, UiTextAlignH::Center);
        assert_eq!(t.v_align, UiTextAlignV::Bottom);
        assert_eq!(record.ui_outline.unwrap().width, 3.0);
        assert_eq!(record.ui_shadow.unwrap().offset, [2.0, 4.0]);
        assert!(mask(&mut record, &json!({"_type":3})).is_err());
        record.ui_image = Some(Default::default());
        mask(&mut record, &json!({"_type":3,"_alphaThreshold":0.35})).unwrap();
        let m = record.ui_mask.unwrap();
        assert!(!m.show_mask_graphic);
        assert_eq!(m.alpha_cutoff, 0.35);
    }
}
