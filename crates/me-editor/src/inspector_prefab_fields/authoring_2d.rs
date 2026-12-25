//! Inspector controls for the 2D Prefab authoring fields.

use crate::{inspector_panel::line_renderer_2d as line, physics_2d::interpolation, state::EditorState};
use me_ecs::Entity;

pub(in super::super) const COMPONENTS: &[(&str, &str, &str)] = &[
    ("one_way_platform_2d", "P2FoldOneWay", "P2OneWayMenu"),
    ("line_renderer_2d", "Line2DFold", line::MENU),
    ("particle_system_2d", "Particle2DFoldComponent", "Particle2DComponentMenu"),
];

pub(super) const FIELDS: &[(&str, &[&str])] = &[
    ("light_2d.height", &["Slider_Light2dHeight", "Input_Light2dHeight", "Light2dHeightReadonly"]),
    ("rigid_body_2d.interpolation", &[interpolation::PICK, "P2Interpolation::readonly"]),
    ("particle_system_2d.collision", &["Particle2DCollisionEnabled"]),
    ("one_way_platform_2d.enabled", &["P2OneWayEnabled", "P2OneWayEnabled::readonly"]),
    ("one_way_platform_2d.local_up", &["CanvasEdit_P2_OneWayUp_0", "CanvasEdit_P2_OneWayUp_1", "CanvasEdit_P2_OneWayUp_0::readonly", "CanvasEdit_P2_OneWayUp_1::readonly"]),
    ("one_way_platform_2d.surface_arc_deg", &["CanvasEdit_P2_OneWayArc_0", "Slider_P2OneWayArc", "CanvasEdit_P2_OneWayArc_0::readonly", "Slider_P2OneWayArc::readonly"]),
    ("one_way_platform_2d.max_penetration", &["CanvasEdit_P2_OneWayPenetration_0", "P2OneWayPenScrub", "CanvasEdit_P2_OneWayPenetration_0::readonly"]),
    ("line_renderer_2d.enabled", &["Line2DEnabled"]),
    ("line_renderer_2d.points", &["Line2DEditPoints", "Line2DEditPoints::Disabled"]),
    ("line_renderer_2d.closed", &["Line2DClosed"]),
    ("line_renderer_2d.width", &["Line2DWidth"]),
    ("line_renderer_2d.color", &[line::COLOR]),
    ("line_renderer_2d.sorting_layer", &[line::LAYER]),
    ("line_renderer_2d.order_in_layer", &["Line2DOrder"]),
];

pub(in super::super) fn reveal(state: &mut EditorState, entity: Entity, key: &str) {
    if key == "particle_system_2d.collision" { state.particle_inspector.reveal_collision(); }
    else if key == "particle_system_2d" { state.particle_inspector.expand(); }
    else if (key == "line_renderer_2d" || key.starts_with("line_renderer_2d.")) && state.line_renderer_2d.collapsed_for == Some(entity) {
        state.line_renderer_2d.collapsed_for = None;
    }
}

pub(in super::super) fn fallback(key: &str) -> Option<String> {
    if key == "particle_system_2d.collision" { return Some("Particle2DFoldCollision".into()); }
    FIELDS.iter().any(|(field, _)| *field == key).then(|| format!("RevertField_{key}"))
}
