use me_ecs::LocalTransform;
use me_physics::{BodyKind, CharacterController3D, Collider3D, ColliderGeometry3D, ColliderShape3D, CompoundColliderPart3D, RigidBody3D};
use me_scene::{SceneName, capture_scene_document};
use std::path::Path;

pub(super) fn export(directory: &Path) -> super::Result {
    let mut app = crate::build_editor_app(true);
    let col = Collider3D::default();
    let compound = ColliderGeometry3D::Compound { parts: vec![
        CompoundColliderPart3D { shape: col.shape, translation: [-0.3, 0.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0] },
        CompoundColliderPart3D { shape: ColliderShape3D::Ball { radius: 0.35 }, translation: [0.65, 0.15, 0.0], rotation: [0.0, 0.0, 0.0, 1.0] },
    ] };
    let hull = ColliderGeometry3D::ConvexHull { points: vec![[-0.6, -0.5, -0.5], [0.6, -0.5, -0.5], [0.0, -0.5, 0.6], [0.0, 0.7, 0.1]] };
    let mesh = ColliderGeometry3D::TriMesh { vertices: vec![[-0.8, 0.0, -0.6], [0.8, 0.0, -0.6], [-0.8, 0.0, 0.6], [0.8, 0.3, 0.6]], indices: vec![[0, 2, 1], [1, 2, 3]] };
    for (name, x, geometry) in [("Compound", -2.0, compound), ("Convex Hull", 0.0, hull), ("Triangle Mesh", 2.0, mesh)] {
        let local = LocalTransform { translation: [x, 0.0, 0.0], ..LocalTransform::IDENTITY };
        app.world.spawn((SceneName(name.into()), local, col, geometry));
    }
    let local = LocalTransform { translation: [0.0, 0.6, -2.0], ..LocalTransform::IDENTITY };
    let body = RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() };
    let collider = Collider3D { shape: ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 }, ..col };
    app.world.spawn((SceneName("Character Controller".into()), local, body, collider, CharacterController3D::default()));
    let document = capture_scene_document(&mut app.world, "Physics 3D Inspector");
    let name = "Physics3DInspector.mscene.ron";
    let path = directory.join(name);
    crate::scene_document::save_scene_document(&path, name, &document).map_err(|error| format!("{}: {error}", path.display()))?;
    println!("Wrote {}", path.display());
    Ok(())
}
