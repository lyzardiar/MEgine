use super::*;
use crate::{insp_widgets::{number_box, number_text, property_message}, inspector_actions::physics, inspector_components::physics_3d as p3};
use me_physics::{BodyKind, Collider2D, Collider3D, ColliderShape2D, RigidBody2D, RigidBody3D};

impl Form<'_> {
    fn numbers(&self, tree: &mut UiTree, ids: &[&str], label: &str) {
        let mut row = None;
        let mut error = None;
        for (i, id) in ids.iter().enumerate() {
            let field = format!("Multi_{id}_Val");
            let Some(binding) = physics::Number::parse(&field) else { continue; };
            let Some((value, enabled)) = binding.shared(self.state, self.app) else { return; };
            let controls = *row.get_or_insert_with(|| property_rows(tree, self.sec, &format!("{field}Row"), label, ids.len() as f32 * 54.0, 3.0).1);
            let axis = (ids.len() > 1).then(|| [("X", pk::AXIS_X), ("Y", pk::AXIS_Y), ("Z", pk::AXIS_Z)][i]);
            let input = format!("Scrub_{field}");
            let invalid = match value {
                Some(v) => number_box(tree, self.state, controls, &input, v, axis),
                None => number_text(tree, self.state, controls, &input, "—".into(), false, axis),
            };
            if !enabled && let Some(&last) = tree.get(controls).and_then(|n| n.children.last()) { p3::make_readonly(tree, last); }
            if invalid { error = binding.validate(&self.state.numeric_draft).err(); }
        }
        if let Some(message) = error { property_message(tree, self.sec, &format!("Multi_{}Error", ids[0]), message, pk::ERR); }
    }

    pub(super) fn physics(&self, tree: &mut UiTree, kind: Kind) {
        let Self { state, app, sec, .. } = *self;
        let enabled = self.enabled && state.inspected_entities().iter().all(|&e| physics::enabled(app, e, kind, ""));
        let form = Form { enabled, ..*self };
        let flat = matches!(kind, Kind::RigidBody2D | Kind::Collider2D);
        if matches!(kind, Kind::RigidBody | Kind::RigidBody2D) {
            let mode = header::common(state, app, |a, e| if flat { a.world.get::<RigidBody2D>(e).map(|b| b.kind) } else { a.world.get::<RigidBody3D>(e).map(|b| b.kind) }).flatten();
            let label = mode.map(|v| match v { BodyKind::Dynamic => "Dynamic", BodyKind::Fixed => "Fixed", BodyKind::KinematicPosition => "Kinematic" });
            if flat { form.picker(tree, "P2BodyKind", "Body Type", label, OpenMenu::CanvasPicker); }
            else { form.picker(tree, "RbKindPickBtn", "Body Type", label, OpenMenu::BodyKindPick); }
            for (ids, field, label) in [
                (&["P2_GravityScale_0"][..], p3::Field::GravityScale, "Gravity Scale"),
                (&["P2_LinearDamping_0"], p3::Field::LinDamp, "Linear Damping"),
                (&["P2_AngularDamping_0"], p3::Field::AngDamp, "Angular Damping"),
                (&["P2_Velocity_0", "P2_Velocity_1"], p3::Field::LinVel, "Velocity"),
                (&["P2_AngularVelocity_0"], p3::Field::AngVel, "Angular Velocity"),
            ] { self.numbers(tree, if flat { ids } else { field.ids() }, label); }
            return;
        }
        let complex = !flat && p3::advanced::geometry::has_any(app, state.inspected_entities());
        if flat {
            let shape = header::common(state, app, |a, e| a.world.get::<Collider2D>(e).map(|c| match c.shape {
                ColliderShape2D::Cuboid { .. } => "Box", ColliderShape2D::Ball { .. } => "Circle",
                ColliderShape2D::CapsuleX { .. } | ColliderShape2D::CapsuleY { .. } => "Capsule",
                ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. } => "Polygon", ColliderShape2D::Edge { .. } => "Edge",
            })).flatten();
            form.picker(tree, "P2Shape", "Shape", shape, OpenMenu::CanvasPicker);
            if shape == Some("Capsule") {
                let dir = header::common(state, app, |a, e| a.world.get::<Collider2D>(e).map(|c| if matches!(c.shape, ColliderShape2D::CapsuleX { .. }) { "X" } else { "Y" })).flatten();
                form.picker(tree, "P2Direction", "Direction", dir, OpenMenu::CanvasPicker);
            }
        } else {
            let shape = p3::advanced::geometry::shape_label(app, state.inspected_entities());
            form.picker(tree, "ColShapePickBtn", "Shape", shape, OpenMenu::ColliderShapePick);
            if complex {
                let width = crate::insp_widgets::inspector_available_width(tree, sec);
                p3::advanced::build_multi_geometry(tree, app, state, sec, width);
            }
            if !complex && shape == Some("Capsule") {
                let axis = header::common(state, app, |a, e| a.world.get::<Collider3D>(e).and_then(|c| p3::capsule(c.shape)).map(|c| c.0)).flatten();
                let row = property_rows(tree, sec, "MultiCapsuleAxis", "Direction", 84.0, 3.0).1;
                for (i, id) in p3::DIRECTIONS.into_iter().enumerate() {
                    let button = kit::text_btn(tree, state, id, None, ["X", "Y", "Z"][i], false, 24.0, true, axis == Some(i), pk::TEXT);
                    if !enabled { p3::make_readonly(tree, button); }
                    tree.add_child(row, button);
                }
            }
        }
        for (ids, field, label) in [
            (&["P2_Extents_0", "P2_Extents_1"][..], p3::Field::Half, "Half Extents"),
            (&["P2_Radius_0"], p3::Field::Radius, "Radius"),
            (&["P2_HalfLength_0"], p3::Field::HalfHeight, "Segment Half Length"),
            (&["P2_Offset_0", "P2_Offset_1"], p3::Field::Offset, "Offset"),
            (&["P2_Friction_0"], p3::Field::Friction, "Friction"),
            (&["P2_Restitution_0"], p3::Field::Bounce, "Bounciness"),
            (&["P2_Density_0"], p3::Field::Density, "Density"),
        ] {
            if complex && matches!(field, p3::Field::Half | p3::Field::Radius | p3::Field::HalfHeight) { continue; }
            self.numbers(tree, if flat { ids } else { field.ids() }, label);
        }
    }
}
