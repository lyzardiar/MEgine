use super::*;
use crate::selection::Selection;
use me_physics::{Collider2D, Collider3D, ColliderShape2D, ColliderShape3D, RigidBody3D};

fn select(p: &mut Probe, targets: &[Entity]) { p.state.select_entities(Selection::group(targets.to_vec()), &p.app); }

fn visible(tree: &UiTree, id: &str) -> bool { tree.iter().any(|(_, n)| n.name == id) }

#[test]
fn add_to_missing_toggle_fold_and_remove_share_history_at_three_widths() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Last"));
        let old = RigidBody3D { gravity_scale: 3.5, enabled: false, ..Default::default() };
        p.app.world.entity_mut(b).insert(old);
        select(&mut p, &[a, b]);
        assert!(!visible(&p.tree(), "Fold_RigidBody"));
        assert_eq!(p.search("rigidbody 3D").as_deref(), Some("AddComp_RigidBody"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert_eq!(p.app.world.get::<RigidBody3D>(a), Some(&RigidBody3D::default()));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        assert!(visible(&p.tree(), "MultiBodyEnabled::mixed"));
        p.click("Fold_RigidBody");
        assert!(!visible(&p.tree(), "MultiBodyEnabled"));
        p.click("Fold_RigidBody");
        p.click("MultiBodyEnabled");
        assert_eq!(p.history(), (2, 0));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&RigidBody3D { enabled: true, ..old }));
        p.menu("CompMenu_RigidBody", "CompCtx_Remove");
        assert!([a, b].iter().all(|&e| p.app.world.get::<RigidBody3D>(e).is_none()));
        assert_eq!(p.history(), (3, 0));
        p.undo();
        p.undo();
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        p.undo();
        assert!(p.app.world.get::<RigidBody3D>(a).is_none());
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        p.redo();
        assert!(visible(&p.tree(), "MultiBodyEnabled::mixed"));
    }
}

#[test]
fn pinned_selection_separates_inspector_and_component_menu_and_restores_shapes() {
    let mut p = Probe::empty(320.0);
    let (a, b, c, d) = (p.entity, p.object("B"), p.object("C"), p.object("D"));
    select(&mut p, &[a, b]);
    p.click("InspLockBtn");
    select(&mut p, &[c, d]);
    assert_eq!(p.search("circle collider 2d").as_deref(), Some("P2AddCircle"));
    p.tap(KeyCode::Enter);
    assert_eq!(p.state.inspected_entities(), [a, b]);
    p.state.open_menu = OpenMenu::Component;
    p.command("AddComp_SphereCollider3D");
    for e in [a, b] {
        assert!(matches!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::Ball { .. }));
        assert!(p.app.world.get::<Collider3D>(e).is_none());
    }
    for e in [c, d] {
        assert!(matches!(p.app.world.get::<Collider3D>(e).unwrap().shape, ColliderShape3D::Ball { .. }));
        assert!(p.app.world.get::<Collider2D>(e).is_none());
    }
    p.menu("P2ColliderMenu", "P2RemoveCollider");
    assert_eq!(p.history(), (3, 0));
    assert!([a, b].iter().all(|&e| p.app.world.get::<Collider2D>(e).is_none()));
    p.undo();
    assert!([a, b].iter().all(|&e| p.app.world.get::<Collider2D>(e).is_some()));
}

#[test]
fn paste_new_and_paste_renderer_keep_local_mesh_and_material() {
    let mut p = Probe::empty(320.0);
    let (a, b, source) = (p.entity, p.object("Existing"), p.object("Source"));
    let renderer = MeshRenderer { enabled: false, mesh_id: 2, roughness: 0.32, ..Default::default() };
    let before = MeshRenderer { enabled: true, mesh_id: 1, metallic: 0.77, ..Default::default() };
    p.app.world.entity_mut(source).insert(renderer);
    p.app.world.entity_mut(b).insert(before);
    p.state.select_entity(Some(source), &p.app);
    p.menu("CompMenu_MeshRenderer", "CompCtx_Copy");
    select(&mut p, &[a, b]);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    let first = MeshRenderer { enabled: false, ..Default::default() };
    assert_eq!(p.app.world.get::<MeshRenderer>(a), Some(&first));
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&before));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&MeshRenderer { enabled: false, ..before }));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(p.app.world.get::<MeshRenderer>(a), Some(&first));
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&before));
    p.undo();
    assert!(p.app.world.get::<MeshRenderer>(a).is_none());
}

#[test]
fn locked_playing_and_conflicting_members_prevent_partial_writes() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Last"));
    p.app.world.entity_mut(b).insert(PointLight::default());
    select(&mut p, &[a, b]);
    p.command("AddComp_SpotLight");
    assert!([a, b].iter().all(|&e| p.app.world.get::<SpotLight>(e).is_none()));
    for (locked, playing, paused) in [(true, false, false), (false, true, false), (false, false, true)] {
        if locked { p.state.locked_entities.insert(b.to_bits()); } else { p.state.locked_entities.clear(); }
        (p.state.is_playing, p.state.is_paused) = (playing, paused);
        p.command("AddComp_RigidBody");
        for e in [a, b] {
            assert!(p.app.world.get::<RigidBody3D>(e).is_none());
            p.app.world.entity_mut(e).insert(RigidBody3D::default());
        }
        p.command("MultiBodyEnabled");
        p.state.context_comp = Some(CompKind::RigidBody);
        p.command("CompCtx_Remove");
        for e in [a, b] {
            assert_eq!(p.app.world.get::<RigidBody3D>(e), Some(&RigidBody3D::default()));
            p.app.world.entity_mut(e).remove::<RigidBody3D>();
        }
        assert_eq!(p.history(), (0, 0));
    }
}

#[test]
fn camera_reset_and_removal_check_every_dependency() {
    use me_render::{CameraFollow2D, CameraProjection};
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Last"));
    let first = Camera3D { active: true, projection: CameraProjection::Orthographic, near: 0.73, ..Default::default() };
    let last = Camera3D { active: false, projection: CameraProjection::Perspective, near: 0.6, ..Default::default() };
    p.app.world.entity_mut(a).insert((first, CameraFollow2D::default()));
    p.app.world.entity_mut(b).insert(last);
    select(&mut p, &[a, b]);
    p.menu("CompMenu_Camera", "CompCtx_Reset");
    for (e, old) in [(a, first), (b, last)] {
        assert_eq!(p.app.world.get::<Camera3D>(e), Some(&Camera3D { active: old.active, projection: old.projection, ..Default::default() }));
    }
    p.state.context_comp = Some(CompKind::Camera);
    p.command("CompCtx_Remove");
    assert_eq!(p.history(), (1, 0));
    assert!(p.state.status_message.contains("Camera Follow"));
    p.undo();
    assert_eq!(p.app.world.get::<Camera3D>(a), Some(&first));
    assert_eq!(p.app.world.get::<Camera3D>(b), Some(&last));
}
