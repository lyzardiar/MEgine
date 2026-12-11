use super::*;
use crate::{prefab_variant::PrefabVariantDocument, upgrade_prefab};
use me_app::App;
use me_base::Vec2;
use me_physics::{ColliderShape2D, PhysicsPlugin, QueryFilter2D, sync_bodies_and_colliders_2d};

#[test]
fn edge_archive_round_trips_scene_and_prefab_overrides() {
    let source: PrefabAsset = ron::from_str(r#"(
        schema_version:61, name:"Legacy Prefab", entities:[
            (stable_id:1, name:"Root", tag:"", translation:(0.0,0.0,0.0), rotation:(0.0,0.0,0.0,1.0), scale:(1.0,1.0,1.0),
             collider_2d:Some((shape:CapsuleY(half_height:0.5,radius:0.5),offset:(0.125,0.25),friction:0.75,restitution:0.25,
                               density:4.0,is_sensor:true,collision_mask:64))),
        ],
    )"#).unwrap();
    let base = upgrade_prefab(source).unwrap();
    let original = base.entities[0].collider_2d.as_ref().unwrap();
    assert_eq!(original.shape, ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 });
    let variant = PrefabVariantDocument::from_ron(r#"(
        schema_version:64, name:"Edge Variant", base:(path:"assets/base.prefab.ron"),
        patches:[(source_entity_id:1,fields:[
            (key:"collider_2d.shape",op:Set(Edge(vertices:[(-1.0,0.0),(2.0,0.0),(4.0,0.0)]))),
        ])],
    )"#).unwrap();
    let reloaded_variant = PrefabVariantDocument::from_ron(&variant.to_ron().unwrap()).unwrap();
    let expected = Collider2D { shape: ColliderShape2D::Edge { vertices: vec![[-1.0, 0.0], [2.0, 0.0], [4.0, 0.0]] }, ..original.clone() };
    let prefab = reloaded_variant.materialize(&base).unwrap().template;
    assert_eq!(prefab.entities[0].collider_2d.as_ref(), Some(&expected));
    let restored_prefab = upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    assert_eq!(restored_prefab, prefab);
    let mut world = World::new();
    let map = instantiate_prefab_with_map(&mut world, &restored_prefab, Vec3::ZERO, &[]);
    assert_eq!(world.get::<Collider2D>(map[&1]), Some(&expected));

    let mut entity = prefab.entities[0].clone();
    entity.active = true;
    entity.collider_2d = Some(Collider2D { shape: expected.shape.clone(), ..Default::default() });
    let mut extra = entity.clone();
    extra.stable_id = 2;
    extra.translation[0] = 8.0;
    extra.collider_2d = Some(expected);
    let scene = SceneAsset {
        schema_version: SCENE_SCHEMA_VERSION, name: "Edge scene".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![entity, extra],
    };
    let ron = ron::to_string(&scene).unwrap();
    assert!(ron.contains("Edge(vertices:"));
    let bin = encode_scene_bin(&scene).unwrap();
    assert!(bin.starts_with(binary::SCENE_BIN_MAGIC));
    for reopened in [decode_scene_ron(&ron).unwrap(), decode_scene_bin(&bin).unwrap()] {
        assert_eq!(reopened, scene);
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let map = restore_scene_snapshot(&mut app.world, &reopened);
        sync_bodies_and_colliders_2d(&mut app.world);
        let physics = app.world.resource::<PhysicsWorld2D>();
        let hit = physics.raycast(Vec2::new(-0.5, 1.0), Vec2::NEG_Y, 1.5, true, QueryFilter2D::default()).unwrap();
        assert_eq!(hit.entity, map[&1]);
        assert!((hit.toi - 1.0).abs() <= 1e-4);
    }
}

#[test]
fn edge_archive_keeps_invalid_authored_chain() {
    let scene = decode_scene_ron(r#"(
        schema_version:64, name:"Invalid open chain", entities:[
            (stable_id:1, name:"Root", tag:"", translation:(0.0,0.0,0.0), rotation:(0.0,0.0,0.0,1.0), scale:(1.0,1.0,1.0),
             collider_2d:Some((shape:Edge(vertices:[(0.0,0.0),(2.0,2.0),(0.0,2.0),(2.0,0.0)])))),
        ],
    )"#).unwrap();
    let collider = scene.entities[0].collider_2d.as_ref().unwrap();
    assert!(!collider.shape.is_valid());
    assert_eq!(decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap(), scene);
}
