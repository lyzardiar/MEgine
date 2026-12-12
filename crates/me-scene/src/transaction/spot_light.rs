use super::*;
use me_render::SpotLight;

pub(super) fn spawn(world: &mut World, name: &str, translation: [f32; 3], spawned: &mut Vec<Entity>) -> InverseOp {
    let local = LocalTransform::from_trs(Vec3::from_array(translation), Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::ONE);
    // A replay can allocate a different ECS index. Keep root order independent of that handle.
    let sibling = world.query::<(&LocalTransform, Option<&ParentEntity>, Option<&SiblingIndex>)>().iter(world)
        .filter_map(|(_, parent, index)| if parent.is_none() { index.map(|i| i.0) } else { None }).max().map_or(0, |i| i.saturating_add(1));
    let entity = world.spawn((SiblingIndex(sibling), SceneName(name.into()), SceneTag("EditorCreated".into()), local, WorldTransform::IDENTITY, SpotLight::default())).id();
    spawned.push(entity);
    InverseOp::DespawnSpawned(entity)
}

pub(super) fn set(world: &mut World, entity_bits: u64, light: SpotLight) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(entity_bits)?;
    let mut value = world.get_mut::<SpotLight>(entity).ok_or(TxError::MissingLightingComponent { entity_bits, component: "SpotLight" })?;
    let next = light.normalized();
    if *value == next { return Ok(InverseOp::Noop); }
    Ok(InverseOp::RestoreSpotLight(entity, std::mem::replace(&mut *value, next)))
}

#[test]
fn spot_light_transaction_round_trips_without_converting_to_point() {
    let mut world = World::new();
    let mut log = TransactionLog::new(8);
    let batch = |op| TransactionBatch { label: "spot".into(), ops: vec![op] };
    let (_, entities) = log.apply(&mut world, batch(SceneOp::SpawnSpotLight { name: "SpotLight_0".into(), translation: [0.0, 3.0, 0.0] })).unwrap();
    let entity = entities[0];
    assert!(world.get::<PointLight>(entity).is_none());
    let light = SpotLight { inner_angle_deg: 28.0, outer_angle_deg: 18.0, range: 8.0, ..Default::default() };
    log.apply(&mut world, batch(SceneOp::SetSpotLight { entity_bits: entity.to_bits(), light })).unwrap();
    assert_eq!(world.get::<SpotLight>(entity), Some(&light.normalized()));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SpotLight>(entity), Some(&SpotLight::default()));
    log.redo(&mut world).unwrap();
    let scene = crate::capture_scene_document(&mut world, "spot");
    log.undo(&mut world).unwrap();
    log.undo(&mut world).unwrap();
    world.spawn_empty();
    log.redo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    assert_eq!(crate::capture_scene_document(&mut world, "spot"), scene);
    let bytes = crate::format::encode_scene_bin(&scene).unwrap();
    let cooked = crate::format::decode_scene_bin(&bytes).unwrap();
    assert_eq!(cooked.entities[0].spot_light, Some(light.normalized()));
    assert!(cooked.entities[0].point_light.is_none());
}
