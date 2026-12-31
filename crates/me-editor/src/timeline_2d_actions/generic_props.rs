//! Editor integration for the 24 generic component property 2D clip tracks.

use super::*;
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use me_anim::anim2d::{GenericDomain, GenericProperty, Track2D, TrackKind2D};
use me_audio::AudioSource;
use me_render::{Camera3D, DirectionalLight, Light2D, MeshRenderer, PointLight, PostProcessVolume3D, SpotLight};
use me_scene::RectTransform;
use me_ui::{UiNodeId, UiStyle, UiTree};

const CATEGORIES: [&str; 7] = [
    "Transform",
    "RectTransform",
    "Mesh",
    "Lighting",
    "Camera",
    "Audio",
    "Post-Process",
];

pub(crate) fn add_menu(state: &EditorState, world: &World, slot: u32) -> MenuEntry {
    let target = state.anim2d.owner.and_then(|owner| slot_target(world, owner, slot));
    let active_clip = clip(state);
    let categories = CATEGORIES
        .into_iter()
        .enumerate()
        .map(|(cat_idx, cat)| {
            let items = GenericProperty::ALL
                .iter()
                .enumerate()
                .filter(|(_, prop)| prop.category() == cat)
                .map(|(idx, &prop)| {
                    let exists = active_clip.is_some_and(|c| {
                        c.tracks
                            .iter()
                            .any(|t| t.slot == slot && t.kind.property() == TrackProperty2D::Generic(prop))
                    });
                    let suffix = if exists {
                        "✓ Added"
                    } else if target.is_some_and(|e| has_component(world, e, prop)) {
                        ""
                    } else {
                        "+"
                    };
                    item_ex(
                        format!("Anim2dAddGenericTrack_{slot}_{idx}"),
                        None,
                        prop.label(),
                        suffix,
                        !exists,
                        false,
                    )
                })
                .collect();
            submenu(format!("Tl2dGenericCat_{slot}_{cat_idx}"), None, cat, items)
        })
        .collect();
    submenu(format!("Tl2dGenericProps_{slot}"), None, "Generic Properties", categories)
}

pub(crate) fn choice(name: &str, state: &mut EditorState) -> bool {
    let Some(rest) = name.strip_prefix("Anim2dAddGenericTrack_") else { return false };
    let Some((slot_s, idx_s)) = rest.split_once('_') else { return true };
    let (Ok(slot), Ok(idx)) = (slot_s.parse::<u32>(), idx_s.parse::<usize>()) else { return true };
    let Some(&prop) = GenericProperty::ALL.get(idx) else { return true };
    let property = TrackProperty2D::Generic(prop);
    let mut selected = None;
    state.anim2d.edit(|clip| {
        if clip.tracks.iter().all(|t| t.slot != slot || t.kind.property() != property) {
            selected = Some(clip.tracks.len());
            clip.tracks.push(Track2D::new(slot, property.empty_kind()));
        }
    });
    if let Some(track) = selected {
        state.anim2d.clear_events();
        state.anim2d.selection = Some(KeySelection { track, tick: None });
    }
    true
}

pub(crate) fn has_component(world: &World, entity: Entity, prop: GenericProperty) -> bool {
    use GenericProperty::*;
    match prop {
        LocalScale | LocalRotationZ => world.get::<me_ecs::LocalTransform>(entity).is_some(),
        RectSizeDelta => world.get::<RectTransform>(entity).is_some(),
        MeshBaseColor | MeshOpacity | MeshMetallic | MeshRoughness | MeshEmissive => {
            world.get::<MeshRenderer>(entity).is_some()
        }
        PointLightColor | PointLightIntensity | PointLightRange => {
            world.get::<PointLight>(entity).is_some()
        }
        DirLightColor | DirLightIntensity => world.get::<DirectionalLight>(entity).is_some(),
        SpotLightColor | SpotLightIntensity | SpotLightRange => {
            world.get::<SpotLight>(entity).is_some()
        }
        Light2DColor | Light2DIntensity | Light2DRadius => world.get::<Light2D>(entity).is_some(),
        CameraFov | CameraOrthoSize => world.get::<Camera3D>(entity).is_some(),
        AudioVolume | AudioPitch => world.get::<AudioSource>(entity).is_some(),
        PostProcessWeight => world.get::<PostProcessVolume3D>(entity).is_some(),
    }
}

pub(crate) fn author_value(world: &World, entity: Entity, prop: GenericProperty) -> Option<TrackValue2D> {
    use GenericProperty::*;
    Some(match prop {
        LocalScale => TrackValue2D::Vec3(world.get::<me_ecs::LocalTransform>(entity)?.scale),
        LocalRotationZ => {
            let deg = crate::theme_ext::quat_to_euler_deg(world.get::<me_ecs::LocalTransform>(entity)?.rotation)[2];
            TrackValue2D::Scalar(deg)
        }
        RectSizeDelta => TrackValue2D::Vec2(world.get::<RectTransform>(entity)?.size_delta),
        MeshBaseColor => {
            let c = world.get::<MeshRenderer>(entity)?.base_color;
            TrackValue2D::Vec3([c[0], c[1], c[2]].map(|v| prop.clamp_scalar(v)))
        }
        MeshOpacity => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<MeshRenderer>(entity)?.base_color[3])),
        MeshMetallic => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<MeshRenderer>(entity)?.metallic)),
        MeshRoughness => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<MeshRenderer>(entity)?.roughness)),
        MeshEmissive => {
            let e = world.get::<MeshRenderer>(entity)?.emissive;
            TrackValue2D::Vec3(e.map(|v| prop.clamp_scalar(v)))
        }
        PointLightColor => TrackValue2D::Vec3(world.get::<PointLight>(entity)?.color.map(|v| prop.clamp_scalar(v))),
        PointLightIntensity => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<PointLight>(entity)?.intensity)),
        PointLightRange => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<PointLight>(entity)?.range)),
        DirLightColor => TrackValue2D::Vec3(world.get::<DirectionalLight>(entity)?.color.map(|v| prop.clamp_scalar(v))),
        DirLightIntensity => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<DirectionalLight>(entity)?.intensity)),
        SpotLightColor => TrackValue2D::Vec3(world.get::<SpotLight>(entity)?.color.map(|v| prop.clamp_scalar(v))),
        SpotLightIntensity => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<SpotLight>(entity)?.intensity)),
        SpotLightRange => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<SpotLight>(entity)?.range)),
        Light2DColor => TrackValue2D::Vec3(world.get::<Light2D>(entity)?.color.map(|v| prop.clamp_scalar(v))),
        Light2DIntensity => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<Light2D>(entity)?.intensity)),
        Light2DRadius => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<Light2D>(entity)?.outer_radius)),
        CameraFov => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<Camera3D>(entity)?.fov_y_degrees)),
        CameraOrthoSize => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<Camera3D>(entity)?.orthographic_size)),
        AudioVolume => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<AudioSource>(entity)?.volume)),
        AudioPitch => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<AudioSource>(entity)?.pitch as f32)),
        PostProcessWeight => TrackValue2D::Scalar(prop.clamp_scalar(world.get::<PostProcessVolume3D>(entity)?.weight)),
    })
}

pub(crate) fn track_label(property: TrackProperty2D) -> String {
    match property {
        TrackProperty2D::Generic(prop) => prop.label().to_owned(),
        _ => format!("{property:?}"),
    }
}

pub(crate) fn axis_labels(property: TrackProperty2D) -> [&'static str; 5] {
    match property {
        TrackProperty2D::BonePose2D(_) => ["Position X", "Position Y", "Rotation Z", "Scale X", "Scale Y"],
        TrackProperty2D::SpriteRgb | TrackProperty2D::ImageRgb | TrackProperty2D::TextRgb => {
            ["Red", "Green", "Blue", "", ""]
        }
        TrackProperty2D::SpriteOpacity
        | TrackProperty2D::ImageOpacity
        | TrackProperty2D::TextOpacity
        | TrackProperty2D::ImageFillAmount => ["Value", "", "", "", ""],
        TrackProperty2D::Generic(prop) => {
            let mut out = [""; 5];
            for (slot, label) in out.iter_mut().zip(prop.axis_labels().iter()) {
                *slot = label;
            }
            out
        }
        _ => ["X", "Y", "Z", "", ""],
    }
}

pub(crate) fn is_unit_range(property: TrackProperty2D) -> bool {
    match property {
        TrackProperty2D::Generic(prop) => prop.domain() == GenericDomain::Unit01,
        TrackProperty2D::AnchoredPosition
        | TrackProperty2D::LocalTranslation
        | TrackProperty2D::BonePose2D(_) => false,
        _ => true,
    }
}

pub(crate) fn value_channel(value: &TrackValue2D, index: usize) -> Option<f32> {
    match *value {
        TrackValue2D::Scalar(v) if index == 0 => Some(v),
        TrackValue2D::Vec2(v) => v.get(index).copied(),
        TrackValue2D::Vec3(v) => v.get(index).copied(),
        _ => None,
    }
}

pub(crate) fn set_channel(prop: GenericProperty, value: &mut TrackValue2D, index: usize, number: f32) -> bool {
    if !number.is_finite() {
        return false;
    }
    let clamped = prop.clamp_scalar(number);
    match value {
        TrackValue2D::Scalar(v) if index == 0 => *v = clamped,
        TrackValue2D::Vec2(v) if index < 2 => v[index] = clamped,
        TrackValue2D::Vec3(v) if index < 3 => v[index] = clamped,
        _ => return false,
    }
    true
}

pub(crate) fn cycle_interpolation(track: &mut TrackKind2D) -> bool {
    use me_anim::CurveInterpMode;
    use TrackKind2D::*;
    let mode = match track {
        GenericScalar { interpolation, .. }
        | GenericVec2 { interpolation, .. }
        | GenericVec3 { interpolation, .. } => interpolation,
        _ => return false,
    };
    *mode = match mode {
        CurveInterpMode::Stepped => CurveInterpMode::Linear,
        CurveInterpMode::Linear => CurveInterpMode::Smooth,
        CurveInterpMode::Smooth => CurveInterpMode::Stepped,
    };
    true
}

pub(crate) fn can_add_missing_component(world: &World, target: Entity, property: TrackProperty2D) -> bool {
    let has_3d_light = world.get::<DirectionalLight>(target).is_some()
        || world.get::<PointLight>(target).is_some()
        || world.get::<SpotLight>(target).is_some();
    match super::component(property) {
        "LocalTransform" | "MeshRenderer" => false,
        "PointLight" | "DirectionalLight" | "SpotLight" => !has_3d_light,
        "AudioSource" => world.get::<me_ecs::LocalTransform>(target).is_some(),
        _ => true,
    }
}

pub(crate) fn add_missing_component(state: &mut EditorState, app: &mut App, target: Entity, property: TrackProperty2D) {
    if !can_add_missing_component(&app.world, target, property) {
        return;
    }
    let entity_bits = target.to_bits();
    match super::component(property) {
        "LocalTransform" | "MeshRenderer" => {}
        "SpriteRenderer" => crate::inspector_2d_actions::add_component(state, app, target, "Sprite"),
        "UiImage" => crate::inspector_2d_actions::add_component(state, app, target, "Image"),
        "UiText" => crate::inspector_2d_actions::add_component(state, app, target, "Text"),
        "RectTransform" => crate::canvas_ops::edit_components(state, app, target, "Add RectTransform", [CanvasComponentEdit::Rect(Some(RectTransform::default()))]),
        "SpriteSkin2D" => {
            let value = Some(me_scene::SerializedSpriteSkin2D::from(&me_render::SpriteSkin2D::default()));
            state.commit_tx(app, me_scene::TransactionBatch { label: "Add Sprite Skin 2D".into(), ops: vec![me_scene::SceneOp::SetSpriteSkin2D { entity_bits, value }] });
        }
        "PointLight" => crate::canvas_ops::edit_components(state, app, target, "Add Point Light", [CanvasComponentEdit::PointLight(Some(Default::default()))]),
        "DirectionalLight" => crate::canvas_ops::edit_components(state, app, target, "Add Directional Light", [CanvasComponentEdit::DirectionalLight(Some(Default::default()))]),
        "SpotLight" => crate::canvas_ops::edit_components(state, app, target, "Add Spot Light", [CanvasComponentEdit::SpotLight(Some(Default::default()))]),
        "Light2D" => {
            state.commit_tx(app, me_scene::TransactionBatch { label: "Add Light 2D".into(), ops: vec![me_scene::SceneOp::AddLight2D { entity_bits, light: Light2D::default() }] });
        }
        "Camera3D" => crate::canvas_ops::edit_components(state, app, target, "Add Camera", [CanvasComponentEdit::Camera(Some(Camera3D { active: false, ..Default::default() }))]),
        "AudioSource" => {
            state.commit_tx(app, me_scene::TransactionBatch { label: "Add Audio Source".into(), ops: vec![me_scene::SceneOp::SetAudioSource { entity_bits, value: Some(Default::default()) }] });
        }
        "PostProcessVolume3D" => {
            state.commit_tx(app, me_scene::TransactionBatch { label: "Add Post Process Volume 3D".into(), ops: vec![me_scene::SceneOp::SetPostProcessVolume3D { entity_bits, volume: Some(Box::new(Default::default())) }] });
        }
        _ => {}
    }
}

pub(crate) fn footer_fields(
    tree: &mut UiTree,
    state: &EditorState,
    edit: UiNodeId,
    prop: GenericProperty,
    value: &TrackValue2D,
) {
    use crate::inspector_anim2d::{button, field};
    use crate::theme_ext::pk;
    use crate::timeline_2d_panel::text;
    let labels = prop.axis_labels();
    match *value {
        TrackValue2D::Scalar(v) => {
            text(tree, edit, "Tl2dKeyFooter::axis_0", labels.first().copied().unwrap_or("Value"), pk::MUTED, None);
            field(tree, state, edit, "Input_Tl2dValue_0", 48.0, &format!("{v:.3}"));
        }
        TrackValue2D::Vec2(values) => {
            for (index, v) in values.into_iter().enumerate() {
                text(tree, edit, &format!("Tl2dKeyFooter::axis_{index}"), labels.get(index).copied().unwrap_or(""), pk::MUTED, None);
                field(tree, state, edit, &format!("Input_Tl2dValue_{index}"), 44.0, &format!("{v:.3}"));
            }
        }
        TrackValue2D::Vec3(values) => {
            if prop.is_color() {
                let rgb = [values[0].clamp(0.0, 1.0), values[1].clamp(0.0, 1.0), values[2].clamp(0.0, 1.0), 1.0];
                let swatch = button(tree, state, edit, "Btn_Tl2dRgb", "RGB", pk::WHITE);
                tree.set_style(swatch, UiStyle {
                    fill_color: rgb,
                    text_color: if rgb[0] + rgb[1] + rgb[2] > 1.6 { pk::TITLE } else { pk::WHITE },
                    ..tree.get(swatch).unwrap().style
                });
            }
            for (index, v) in values.into_iter().enumerate() {
                text(tree, edit, &format!("Tl2dKeyFooter::axis_{index}"), labels.get(index).copied().unwrap_or(""), pk::MUTED, None);
                field(tree, state, edit, &format!("Input_Tl2dValue_{index}"), 42.0, &format!("{v:.3}"));
            }
        }
        _ => {}
    }
}
