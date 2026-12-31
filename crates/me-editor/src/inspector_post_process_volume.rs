//! Inspector section for `PostProcessVolume3D` components.

use crate::insp_widgets::{checkbox_row, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::{ColorGradingSettings, PostProcessVolume3D, PostProcessVolumeShape, VignetteSettings};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

#[cfg(test)]
#[path = "inspector_post_process_volume_tests.rs"]
mod tests;

pub(crate) const FOLD: &str = "Fold_PostProcessVolume3D";
pub(crate) const ADD_COMPONENT: &str = "AddComp_PostProcessVolume3D";

const BLEND_MAX: f32 = 20.0;
const EXPOSURE_MIN: f32 = -8.0;
const EXPOSURE_MAX: f32 = 8.0;
const BLOOM_MAX: f32 = 4.0;
const SIZE_STEP: f32 = 0.5;

pub(crate) fn add_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let already_added = target.is_some_and(|e| app.world.get::<PostProcessVolume3D>(e).is_some());
    let enabled = target.is_some_and(|e| {
        crate::inspector_actions::components::blocked(state, app, e).is_empty()
            && app.world.get::<PostProcessVolume3D>(e).is_none()
    });
    let shortcut = if already_added { "Already added" } else { "" };
    item_ex(ADD_COMPONENT, Some(ic::SPARKLES), "Post-Process Volume 3D", shortcut, enabled, false)
}

pub(crate) fn edit(
    state: &mut EditorState,
    app: &mut App,
    owner: Entity,
    volume: Option<PostProcessVolume3D>,
    label: &str,
) {
    let current = app.world.get::<PostProcessVolume3D>(owner).copied();
    if current == volume {
        return;
    }
    state.commit_tx(app, TransactionBatch {
        label: label.into(),
        ops: vec![SceneOp::SetPostProcessVolume3D {
            entity_bits: owner.to_bits(),
            volume: volume.map(Box::new),
        }],
    });
}

fn add_component(state: &mut EditorState, app: &mut App) {
    let target = state.component_menu_target();
    state.close_menus();
    let Some(owner) = target.filter(|&e| crate::inspector_actions::components::blocked(state, app, e).is_empty()) else {
        return;
    };
    if app.world.get::<PostProcessVolume3D>(owner).is_none() {
        edit(state, app, owner, Some(PostProcessVolume3D::default()), "Add Post-Process Volume 3D");
    }
}

fn shape_text(shape: PostProcessVolumeShape) -> String {
    match shape {
        PostProcessVolumeShape::Box { half_extents: [x, y, z] } => format!("{x:.2} x {y:.2} x {z:.2} m"),
        PostProcessVolumeShape::Sphere { radius } => format!("{radius:.2} m"),
    }
}

fn stepper_row(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    row_name: &str,
    label: &str,
    value_name: &str,
    value_text: &str,
    dec_id: &str,
    inc_id: &str,
) {
    let row = prop_row(tree, parent, row_name, label);
    let dec = kit::icon_btn(tree, state, dec_id, ic::MINUS, 22.0, 11.0, false, pk::TEXT);
    let val = kit::text_grow(tree, value_name, value_text, 11.5, pk::TEXT, FontKind::Sans);
    let inc = kit::icon_btn(tree, state, inc_id, ic::PLUS, 22.0, 11.0, false, pk::TEXT);
    tree.add_child(row, dec);
    tree.add_child(row, val);
    tree.add_child(row, inc);
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(vol) = app.world.get::<PostProcessVolume3D>(owner).copied() else { return; };
    let open = !state.canvas_fields_folded.contains(FOLD);
    component_header(tree, state, parent, FOLD, Some((ic::SPARKLES, pk::IC_IMAGE)), "Post-Process Volume 3D", open, None);
    if !open {
        return;
    }
    let body = section_body(tree, "PostProcessVolume3DBody");
    let bits = owner.to_bits();

    checkbox_row(tree, body, &format!("PpvEnabledToggle@{bits}"), "Enabled", vol.enabled);
    checkbox_row(tree, body, &format!("PpvGlobalToggle@{bits}"), "Is Global", vol.is_global);

    if !vol.is_global {
        let is_box = matches!(vol.shape, PostProcessVolumeShape::Box { .. });
        let shape_row = prop_row(tree, body, "PpvShapeRow", "Shape");
        let box_btn = kit::text_btn(tree, state, &format!("PpvShapeBoxBtn@{bits}"), Some(ic::BOX), "Box", false, 22.0, true, is_box, pk::TEXT);
        let sph_btn = kit::text_btn(tree, state, &format!("PpvShapeSphereBtn@{bits}"), Some(ic::CIRCLE), "Sphere", false, 22.0, true, !is_box, pk::TEXT);
        tree.add_child(shape_row, box_btn);
        tree.add_child(shape_row, sph_btn);

        let size_label = if is_box { "Half Extents" } else { "Radius" };
        let size_text = shape_text(vol.shape);
        stepper_row(
            tree,
            state,
            body,
            "PpvSizeRow",
            size_label,
            "PpvSizeValue",
            &size_text,
            &format!("PpvSizeDecBtn@{bits}"),
            &format!("PpvSizeIncBtn@{bits}"),
        );
        slider_row(tree, body, &format!("Slider_PpvBlendDist@{bits}"), "Blend Distance", vol.blend_distance, 0.0, BLEND_MAX);
    }

    slider_row(tree, body, &format!("Slider_PpvWeight@{bits}"), "Weight", vol.weight, 0.0, 1.0);
    stepper_row(
        tree,
        state,
        body,
        "PpvPriorityRow",
        "Priority",
        "PpvPriorityValue",
        &vol.priority.to_string(),
        &format!("PpvPriorityDecBtn@{bits}"),
        &format!("PpvPriorityIncBtn@{bits}"),
    );

    checkbox_row(tree, body, &format!("PpvExposureToggle@{bits}"), "Exposure EV", vol.exposure_ev.is_some());
    if let Some(ev) = vol.exposure_ev {
        slider_row(tree, body, &format!("Slider_PpvExposure@{bits}"), "  EV", ev, EXPOSURE_MIN, EXPOSURE_MAX);
    }

    checkbox_row(tree, body, &format!("PpvBloomToggle@{bits}"), "Bloom Intensity", vol.bloom_intensity.is_some());
    if let Some(bloom) = vol.bloom_intensity {
        slider_row(tree, body, &format!("Slider_PpvBloom@{bits}"), "  Intensity", bloom, 0.0, BLOOM_MAX);
    }

    checkbox_row(tree, body, &format!("PpvColorGradingToggle@{bits}"), "Color Grading", vol.color_grading.is_some());
    if let Some(cg) = vol.color_grading {
        slider_row(tree, body, &format!("Slider_PpvColorTemp@{bits}"), "  Temperature", cg.temperature, -1.0, 1.0);
        slider_row(tree, body, &format!("Slider_PpvColorSat@{bits}"), "  Saturation", cg.saturation, -1.0, 1.0);
    }

    checkbox_row(tree, body, &format!("PpvVignetteToggle@{bits}"), "Vignette", vol.vignette.is_some());
    if let Some(vig) = vol.vignette {
        slider_row(tree, body, &format!("Slider_PpvVignetteIntensity@{bits}"), "  Intensity", vig.intensity, 0.0, 1.0);
    }

    let rm = kit::text_btn(tree, state, &format!("RemovePpvBtn@{bits}"), Some(ic::TRASH_2), "Remove Volume", false, 22.0, true, false, pk::ERR);
    tree.add_child(body, rm);
    tree.add_child(parent, body);
}

fn parse_entity(id: &str, prefix: &str) -> Option<Entity> {
    let bits = id.strip_prefix(prefix)?.parse::<u64>().ok()?;
    Entity::try_from_bits(bits)
}

fn step_shape(shape: PostProcessVolumeShape, delta: f32) -> PostProcessVolumeShape {
    match shape {
        PostProcessVolumeShape::Box { half_extents } => PostProcessVolumeShape::Box {
            half_extents: half_extents.map(|v| (if v.is_finite() { v } else { 0.0 } + delta).max(0.0)),
        },
        PostProcessVolumeShape::Sphere { radius } => PostProcessVolumeShape::Sphere {
            radius: (if radius.is_finite() { radius } else { 0.0 } + delta).max(0.0),
        },
    }
}

fn edit_volume(
    name: &str,
    prefix: &str,
    label: &str,
    state: &mut EditorState,
    app: &mut App,
    mutate: impl FnOnce(&mut PostProcessVolume3D),
) -> bool {
    let Some(owner) = parse_entity(name, prefix) else { return false; };
    if let Some(mut vol) = app.world.get::<PostProcessVolume3D>(owner).copied() {
        mutate(&mut vol);
        edit(state, app, owner, Some(vol), label);
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == ADD_COMPONENT {
        add_component(state, app);
        return true;
    }
    if let Some(owner) = parse_entity(name, "RemovePpvBtn@") {
        edit(state, app, owner, None, "Remove Post-Process Volume 3D");
        return true;
    }
    edit_volume(name, "PpvEnabledToggle@", "Toggle Post-Process Volume Enabled", state, app, |v| v.enabled = !v.enabled)
        || edit_volume(name, "PpvGlobalToggle@", "Toggle Post-Process Volume Global", state, app, |v| v.is_global = !v.is_global)
        || edit_volume(name, "PpvShapeBoxBtn@", "Set Post-Process Volume Shape Box", state, app, |v| {
            if let PostProcessVolumeShape::Sphere { radius } = v.shape {
                let r = if radius.is_finite() { radius.max(0.0) } else { 5.0 };
                v.shape = PostProcessVolumeShape::Box { half_extents: [r, r, r] };
            }
        })
        || edit_volume(name, "PpvShapeSphereBtn@", "Set Post-Process Volume Shape Sphere", state, app, |v| {
            if let PostProcessVolumeShape::Box { half_extents: [x, y, z] } = v.shape {
                let max = x.max(y).max(z);
                v.shape = PostProcessVolumeShape::Sphere { radius: if max.is_finite() { max.max(0.0) } else { 5.0 } };
            }
        })
        || edit_volume(name, "PpvSizeDecBtn@", "Decrease Post-Process Volume Size", state, app, |v| v.shape = step_shape(v.shape, -SIZE_STEP))
        || edit_volume(name, "PpvSizeIncBtn@", "Increase Post-Process Volume Size", state, app, |v| v.shape = step_shape(v.shape, SIZE_STEP))
        || edit_volume(name, "PpvPriorityDecBtn@", "Decrease Post-Process Volume Priority", state, app, |v| v.priority = v.priority.saturating_sub(1))
        || edit_volume(name, "PpvPriorityIncBtn@", "Increase Post-Process Volume Priority", state, app, |v| v.priority = v.priority.saturating_add(1))
        || edit_volume(name, "PpvExposureToggle@", "Toggle Post-Process Exposure Override", state, app, |v| {
            v.exposure_ev = if v.exposure_ev.is_some() { None } else { Some(0.0) };
        })
        || edit_volume(name, "PpvBloomToggle@", "Toggle Post-Process Bloom Override", state, app, |v| {
            v.bloom_intensity = if v.bloom_intensity.is_some() { None } else { Some(0.5) };
        })
        || edit_volume(name, "PpvColorGradingToggle@", "Toggle Post-Process Color Grading Override", state, app, |v| {
            v.color_grading = if v.color_grading.is_some() { None } else { Some(ColorGradingSettings { enabled: true, ..Default::default() }) };
        })
        || edit_volume(name, "PpvVignetteToggle@", "Toggle Post-Process Vignette Override", state, app, |v| {
            v.vignette = if v.vignette.is_some() { None } else { Some(VignetteSettings { enabled: true, ..Default::default() }) };
        })
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    if !t.is_finite() {
        return false;
    }
    let t = t.clamp(0.0, 1.0);
    edit_volume(id, "Slider_PpvBlendDist@", "Edit Post-Process Blend Distance", state, app, |v| {
        v.blend_distance = t * BLEND_MAX;
    }) || edit_volume(id, "Slider_PpvWeight@", "Edit Post-Process Weight", state, app, |v| {
        v.weight = t;
    }) || edit_volume(id, "Slider_PpvExposure@", "Edit Post-Process Exposure EV", state, app, |v| {
        if v.exposure_ev.is_some() {
            v.exposure_ev = Some((EXPOSURE_MIN + t * (EXPOSURE_MAX - EXPOSURE_MIN)).clamp(-16.0, 16.0));
        }
    }) || edit_volume(id, "Slider_PpvBloom@", "Edit Post-Process Bloom Intensity", state, app, |v| {
        if v.bloom_intensity.is_some() {
            v.bloom_intensity = Some((t * BLOOM_MAX).clamp(0.0, 8.0));
        }
    }) || edit_volume(id, "Slider_PpvColorTemp@", "Edit Post-Process Color Temperature", state, app, |v| {
        if let Some(cg) = &mut v.color_grading {
            cg.temperature = -1.0 + t * 2.0;
        }
    }) || edit_volume(id, "Slider_PpvColorSat@", "Edit Post-Process Color Saturation", state, app, |v| {
        if let Some(cg) = &mut v.color_grading {
            cg.saturation = -1.0 + t * 2.0;
        }
    }) || edit_volume(id, "Slider_PpvVignetteIntensity@", "Edit Post-Process Vignette Intensity", state, app, |v| {
        if let Some(vig) = &mut v.vignette {
            vig.intensity = t;
        }
    })
}
