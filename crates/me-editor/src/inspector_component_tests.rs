use super::*;
use me_physics::{Collider2D, Collider3D, ColliderShape2D, ColliderShape3D, CompositeCollider2D, RigidBody2D, RigidBody3D, RigidBodyInterpolation2D};

impl Probe {
    fn copy_from(&mut self, source: Entity, menu: &str) {
        let before = self.history();
        self.state.select_entity(Some(source), &self.app);
        self.menu(menu, "CompCtx_Copy");
        self.state.select_entity(Some(self.entity), &self.app);
        assert_eq!(self.history(), before);
    }
}

#[test]
fn physics_3d_copy_sections_and_undo_survive_reopen() {
    let mut p = Probe::empty(320.0);
    let source = p.object("Physics Source");
    let body = RigidBody3D { linear_velocity: [1.5, -2.0, 0.25], lock_rotation: [true, false, true], ccd_enabled: true, ..Default::default() };
    let collider = Collider3D { shape: ColliderShape3D::CapsuleZ { half_height: 1.25, radius: 0.3 }, is_sensor: true, collision_mask: 0x41, ..Default::default() };
    p.app.world.entity_mut(source).insert((body, collider));
    p.app.world.entity_mut(p.entity).insert(Collider3D::default());
    let history = p.history();
    p.copy_from(source, "CompMenu_RigidBody");
    p.menu("CompMenu_Collider", "CompCtx_PasteNew");
    assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&body));
    assert_eq!(p.app.world.get::<Collider3D>(p.entity), Some(&Collider3D::default()));
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<RigidBody3D>(p.entity).is_none());
    p.state.redo(&mut p.app).unwrap();
    p.copy_from(source, "CompMenu_Collider");
    p.menu("CompMenu_Collider", "CompCtx_Paste");
    p.command("CompCtx_PasteNew");
    p.menu("CompMenu_Collider", "CompCtx_Paste");
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.menu("CompMenu_Collider", "CompCtx_Reset");
    assert_eq!(p.app.world.get::<Collider3D>(p.entity), Some(&Collider3D::default()));
    p.state.undo(&mut p.app).unwrap();
    p.save_reload("Edit Target");
    assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&body));
    assert_eq!(p.app.world.get::<Collider3D>(p.entity), Some(&collider));
}

#[test]
fn physics_3d_rejects_mutations_while_locked_playing_or_paused() {
    let mut p = Probe::empty(200.0);
    let source = p.object("Body");
    p.app.world.entity_mut(source).insert(RigidBody3D { gravity_scale: 0.25, ..Default::default() });
    p.copy_from(source, "CompMenu_RigidBody");
    let history = p.history();
    for (locked, playing, paused) in [(true, false, false), (false, true, false), (false, false, true)] {
        if locked { p.state.locked_entities.insert(p.entity.to_bits()); } else { p.state.locked_entities.clear(); }
        (p.state.is_playing, p.state.is_paused) = (playing, paused);
        p.state.context_comp = Some(CompKind::RigidBody);
        p.command("CompCtx_PasteNew");
        assert!(p.app.world.get::<RigidBody3D>(p.entity).is_none());
        let before = RigidBody3D { gravity_scale: 2.0, ..Default::default() };
        p.app.world.entity_mut(p.entity).insert(before);
        for id in ["CompCtx_Paste", "CompCtx_Reset", "CompCtx_Remove"] { p.command(id); }
        assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&before));
        p.app.world.entity_mut(p.entity).remove::<RigidBody3D>();
        assert_eq!(p.history(), history);
    }
}

#[test]
fn physics_2d_component_menu_copies_geometry_and_interpolation_without_sharing() {
    let mut p = Probe::empty(320.0);
    let source = p.object("Physics 2D Source");
    let body = RigidBody2D { gravity_scale: 1.5, interpolation: RigidBodyInterpolation2D::Interpolate, ..Default::default() };
    let shape = ColliderShape2D::Polygon { vertices: vec![[-0.6, -0.3], [0.4, -0.3], [0.1, 0.9]] };
    let collider = Collider2D { shape, offset: [0.25, -0.75], friction: 0.375, collision_mask: 0x8000_0001, ..Default::default() };
    p.app.world.entity_mut(source).insert((body, collider.clone()));
    p.app.world.entity_mut(p.entity).insert(RigidBody2D::default());
    let history = p.history();
    p.copy_from(source, "P2BodyMenu");
    p.menu("P2BodyMenu", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<RigidBody2D>(p.entity), Some(&body));
    p.copy_from(source, "P2ColliderMenu");
    p.app.world.get_mut::<Collider2D>(source).unwrap().shape = ColliderShape2D::default();
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    p.menu("P2ColliderMenu", "CompCtx_Paste");
    assert_eq!(p.history(), (history.0 + 2, 0));
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&collider));
    p.menu("P2ColliderMenu", "CompCtx_Reset");
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&Collider2D::default()));
    p.state.undo(&mut p.app).unwrap();
    p.menu("P2BodyMenu", "P2RemoveBody");
    assert!(p.app.world.get::<RigidBody2D>(p.entity).is_none());
    p.state.undo(&mut p.app).unwrap();
    p.save_reload("Edit Target");
    assert_eq!(p.app.world.get::<RigidBody2D>(p.entity), Some(&body));
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&collider));
}

#[test]
fn physics_2d_paste_respects_composite_conflicts_and_locked_inspector() {
    let mut p = Probe::empty(200.0);
    let source = p.object("Edge Source");
    let edge = Collider2D { shape: ColliderShape2D::Edge { vertices: vec![[-1.0, 0.0], [0.0, 0.25], [1.0, -0.2]] }, ..Default::default() };
    p.app.world.entity_mut(source).insert(edge.clone());
    p.copy_from(source, "P2ColliderMenu");
    let history = p.history();
    p.app.world.entity_mut(p.entity).insert(CompositeCollider2D::default());
    assert!(!crate::inspector_actions::components::can_paste_new(&p.state, &p.app));
    p.command("CompCtx_PasteNew");
    assert!(p.app.world.get::<Collider2D>(p.entity).is_none());
    assert_eq!(p.history(), history);
    p.app.world.entity_mut(p.entity).remove::<CompositeCollider2D>();
    p.click("InspLockBtn");
    p.state.select_entity(Some(source), &p.app);
    p.state.open_menu = OpenMenu::Component;
    p.command("P2AddBody");
    assert!(p.app.world.get::<RigidBody2D>(source).is_some());
    assert!(p.app.world.get::<RigidBody2D>(p.entity).is_none());
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&edge));
    p.state.locked_entities.insert(p.entity.to_bits());
    p.state.context_comp = Some(CompKind::Collider2D);
    for id in ["CompCtx_Reset", "P2RemoveCollider"] { p.command(id); }
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&edge));
    assert_eq!(p.history(), (history.0 + 2, 0));
}
