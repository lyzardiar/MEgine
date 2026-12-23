use super::*;
use me_physics::{Collider3D, ColliderShape3D, RigidBody3D};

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
