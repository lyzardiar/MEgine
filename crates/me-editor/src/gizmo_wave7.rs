//! Wireframe Scene-view gizmos for Wave 7 components (`DecalProjector`, `ReflectionProbe3D`).

use crate::state::EditorState;
use me_app::App;
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, WorldTransform};
use me_render::overlay::OverlayLine;
use me_render::{DecalProjector, ReflectionProbe3D};

const DECAL_COLOR: [f32; 4] = [0.22, 0.85, 0.72, 0.92];
const DECAL_ARROW_COLOR: [f32; 4] = [1.0, 0.62, 0.20, 0.98];
const PROBE_COLOR: [f32; 4] = [0.42, 0.76, 1.0, 0.90];
const PROBE_BOX_COLOR: [f32; 4] = [0.68, 0.56, 1.0, 0.90];
const SPHERE_SEGMENTS: usize = 32;

fn push_decal_gizmo(out: &mut Vec<OverlayLine>, wt: &WorldTransform, decal: &DecalProjector) {
    let model = wt.to_mat4();
    if !model.is_finite() { return; }
    let d = decal.normalized();
    let half = Vec3::from_array(d.size) * 0.5;
    super::gizmo_wave12::push_box(out, model, half, DECAL_COLOR);

    // Direction arrow along local -Z showing projection direction.
    let origin = model.transform_point3(Vec3::ZERO);
    let tip = model.transform_point3(Vec3::new(0.0, 0.0, -half.z.max(0.25)));
    out.push(OverlayLine { from: origin, to: tip, color: DECAL_ARROW_COLOR });
    let head = (half.x.min(half.y).min(half.z) * 0.25).clamp(0.08, 0.35);
    let back = -half.z.max(0.25) + head;
    for offset in [
        Vec3::new( head * 0.6, 0.0, back),
        Vec3::new(-head * 0.6, 0.0, back),
        Vec3::new(0.0,  head * 0.6, back),
        Vec3::new(0.0, -head * 0.6, back),
    ] {
        out.push(OverlayLine { from: tip, to: model.transform_point3(offset), color: DECAL_ARROW_COLOR });
    }
}

fn push_reflection_probe_gizmo(out: &mut Vec<OverlayLine>, wt: &WorldTransform, probe: &ReflectionProbe3D) {
    let p = probe.normalized();
    let center = wt.translation();
    if !center.is_finite() { return; }
    if p.box_projection {
        let half = Vec3::from_array(p.box_size) * 0.5;
        let model = Mat4::from_translation(center);
        super::gizmo_wave12::push_box(out, model, half, PROBE_BOX_COLOR);
    } else {
        for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)] {
            super::gizmo_wave12::push_circle(out, center, u, v, p.radius, SPHERE_SEGMENTS, PROBE_COLOR);
        }
    }
}

pub(crate) fn append_lines(
    out: &mut Vec<OverlayLine>,
    app: &App,
    state: &EditorState,
    selected: Option<Entity>,
    selected_transform: Option<&WorldTransform>,
) {
    if !state.show_gizmos || state.scene_is_2d { return; }
    let (Some(entity), Some(wt)) = (selected, selected_transform) else { return; };
    if let Some(decal) = app.world.get::<DecalProjector>(entity) {
        push_decal_gizmo(out, wt, decal);
    }
    if let Some(probe) = app.world.get::<ReflectionProbe3D>(entity) {
        push_reflection_probe_gizmo(out, wt, probe);
    }
}
