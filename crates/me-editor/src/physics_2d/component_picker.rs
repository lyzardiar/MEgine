//! Maps each Inspector option to its component and the popup that owns it.
use crate::inspector_actions::components;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, OpenMenu};
use me_app::App;
use me_ecs::{Component, Entity, World};
use me_physics::{Collider2D, CompositeCollider2D, DistanceJoint2D, FixedJoint2D, HingeJoint2D, OneWayPlatform2D, PrismaticJoint2D, RelativeJoint2D, RigidBody2D, SpringJoint2D};

struct Picker {
    anchor: &'static str,
    present: fn(&World, Entity) -> bool,
    items: &'static [(&'static str, &'static str)],
}

fn has<T: Component>(world: &World, entity: Entity) -> bool {
    world.get::<T>(entity).is_some()
}

const PICKERS: &[Picker] = &[
    Picker { anchor: "P2BodyKind", present: has::<RigidBody2D>, items: &[
        ("P2KindFixed", "Fixed"), ("P2KindDynamic", "Dynamic"), ("P2KindKinematic", "Kinematic"),
    ] },
    Picker { anchor: "P2Shape", present: has::<Collider2D>, items: &[
        ("P2ShapeBox", "Box"), ("P2ShapeCircle", "Circle"), ("P2ShapeCapsule", "Capsule"),
        ("P2ShapePolygon", "Polygon"), ("P2ShapeEdge", "Edge"),
    ] },
    Picker { anchor: "P2Direction", present: has::<Collider2D>, items: &[("P2DirectionX", "X"), ("P2DirectionY", "Y")] },
    Picker { anchor: super::composite::MENU, present: has::<CompositeCollider2D>, items: &[(super::composite::REMOVE, "Remove Component")] },
    Picker { anchor: super::relative::MENU, present: has::<RelativeJoint2D>, items: &[(super::relative::REMOVE, "Remove Component")] },
    Picker { anchor: "P2OneWayMenu", present: has::<OneWayPlatform2D>, items: &[
        ("P2OneWayReset", "Reset"), ("P2OneWayFlip", "Flip Local Up (180°)"), ("P2RemoveOneWay", "Remove Component"),
    ] },
    Picker { anchor: "P2FixedMenu", present: has::<FixedJoint2D>, items: &[
        ("P2FixedReset", "Reset"), ("P2FixedSnapMenu", "Snap Connected Anchor Now"), ("P2FixedRemove", "Remove Component"),
    ] },
    Picker { anchor: "P2HingeMenu", present: has::<HingeJoint2D>, items: &[
        ("P2HingeReset", "Reset"), ("P2HingeSnapMenu", "Snap Connected Anchor Now"), ("P2HingeRemove", "Remove Component"),
    ] },
    Picker { anchor: "P2DistanceMenu", present: has::<DistanceJoint2D>, items: &[
        ("P2DistanceReset", "Reset"), ("P2DistanceSnapMenu", "Snap Connected Anchor Now"), ("P2DistanceRemove", "Remove Component"),
    ] },
    Picker { anchor: "P2SpringMenu", present: has::<SpringJoint2D>, items: &[
        ("P2SpringReset", "Reset"), ("P2SpringSnapMenu", "Snap Connected Anchor Now"), ("P2SpringRemove", "Remove Component"),
    ] },
    Picker { anchor: "P2PrismaticMenu", present: has::<PrismaticJoint2D>, items: &[
        ("P2PrismaticReset", "Reset"), ("P2PrismaticSnapMenu", "Snap Connected Anchor Now"), ("P2PrismaticRemove", "Remove Component"),
    ] },
];

fn definition(anchor: &str) -> Option<&'static Picker> {
    if !anchor.starts_with("P2") { return None; }
    PICKERS.iter().find(|picker| picker.anchor == anchor)
}

pub(crate) fn present(anchor: &str, world: &World, owner: Entity) -> bool {
    definition(anchor).is_some_and(|picker| (picker.present)(world, owner))
}

pub(crate) fn anchor_for_action(id: &str) -> Option<&'static str> {
    if !id.starts_with("P2") { return None; }
    PICKERS.iter().find(|picker| picker.items.iter().any(|&(key, _)| key == id)).map(|picker| picker.anchor)
}

pub(super) fn open(state: &mut EditorState, id: &str) {
    if let Some(picker) = definition(id) {
        components::bind_named_menu(state, OpenMenu::CanvasPicker, picker.anchor);
    }
}

fn rows(picker: &Picker, reason: &str) -> Vec<MenuEntry> {
    picker.items.iter().map(|&(id, label)| {
        let hint = if reason.is_empty() {
            match id {
                "P2KindFixed" => "Static geometry", "P2KindDynamic" => "Responds to forces",
                "P2KindKinematic" => "Follows target pose", _ => "",
            }
        } else { reason };
        item_ex(id, None, label, hint, reason.is_empty(), false)
    }).collect()
}

pub(crate) fn entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    let picker = definition(anchor)?;
    let reason = components::menu_blocked(state, app);
    Some(rows(picker, reason))
}

#[cfg(test)]
pub(super) fn picker_entries(anchor: &str) -> Option<Vec<MenuEntry>> {
    Some(rows(definition(anchor)?, ""))
}
