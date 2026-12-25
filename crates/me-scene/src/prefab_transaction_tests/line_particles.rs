use super::*;
use crate::transaction::ParticleEdit;
use me_physics::{RigidBody2D, RigidBodyInterpolation2D};
use me_render::LineRenderer2D;
use me_vfx::{ParticleCollision2D, ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D, ParticleSystem2D};

const LINE: &str = "line_renderer_2d";
const LINE_FIELDS: [&str; 7] = ["line_renderer_2d.enabled", "line_renderer_2d.points", "line_renderer_2d.closed",
    "line_renderer_2d.width", "line_renderer_2d.color", "line_renderer_2d.sorting_layer", "line_renderer_2d.order_in_layer"];
const WIDTH: &str = "line_renderer_2d.width";
const INTERPOLATION: &str = "rigid_body_2d.interpolation";
const COLLISION: &str = crate::PrefabParticleField::Collision.key();
const COLLISION_SLOT: &str = crate::particle_references::COLLISION;

fn set_line(entity: Entity, value: Option<LineRenderer2D>) -> SceneOp {
    SceneOp::SetLineRenderer2D { entity_bits: entity.to_bits(), value: value.map(Box::new) }
}

fn set_field(entity: Entity, key: &str, value: &impl serde::Serialize) -> SceneOp {
    SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value: Some(PrefabFieldValue::new(value).unwrap()) }
}

fn line_prefab() -> PrefabAsset {
    let mut root = record(10, "Line", "");
    let mut removed = record(12, "Removed", "parent_id: Some(10), sibling_index: 1");
    root.line_renderer_2d = Some(LineRenderer2D::default());
    removed.line_renderer_2d = root.line_renderer_2d.clone();
    PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Lines".into(), entities: vec![
        root, record(11, "Added", "parent_id: Some(10), sibling_index: 0"), removed,
    ] }
}

#[test]
fn prefab_line_renderer_tracks_and_reverts_fields_and_component_presence() {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Lines.prefab.ron".into() };
    let (mut world, a, b) = instantiate_pair(&line_prefab(), source);
    let [owner, added, removed] = [a[0], a[1], a[2]];
    let original = LineRenderer2D::default();
    let custom = LineRenderer2D { enabled: false, points: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]], closed: true, width: 0.5,
        color: [0.25, 0.5, 0.75, 1.0], sorting_layer: "Foreground".into(), order_in_layer: 7 };
    let mut fields = BTreeSet::from(LINE_FIELDS.map(str::to_owned));
    let presence = BTreeSet::from([LINE.into()]);
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![set_line(owner, Some(custom.clone())), set_line(added, Some(custom.clone())), set_line(removed, None)])).unwrap();
    assert_eq!(keys(&world, owner), &fields);
    assert_eq!(keys(&world, added), &presence);
    assert_eq!(keys(&world, removed), &presence);
    assert_eq!(world.get::<LineRenderer2D>(b[0]), Some(&original));
    assert!(world.get::<LineRenderer2D>(b[1]).is_none());
    assert_eq!(world.get::<LineRenderer2D>(b[2]), Some(&original));
    assert!(b.iter().all(|&peer| keys(&world, peer).is_empty()));

    for key in LINE_FIELDS {
        one(&mut log, &mut world, field(owner, key));
        fields.remove(key);
        assert_eq!(keys(&world, owner), &fields, "revert {key}");
    }
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&original));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<LineRenderer2D>(owner).unwrap().order_in_layer, custom.order_in_layer);
    assert_eq!(keys(&world, owner), &BTreeSet::from(["line_renderer_2d.order_in_layer".into()]));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&original));

    one(&mut log, &mut world, set_line(owner, Some(custom.clone())));
    log.apply(&mut world, batch([owner, added, removed].map(|entity| component(entity, LINE)).to_vec())).unwrap();
    assert!(a.iter().all(|&member| keys(&world, member).is_empty()));
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&original));
    assert!(world.get::<LineRenderer2D>(added).is_none());
    assert_eq!(world.get::<LineRenderer2D>(removed), Some(&original));
    log.undo(&mut world).unwrap();
    assert_eq!(keys(&world, owner), &BTreeSet::from(LINE_FIELDS.map(str::to_owned)));
    assert_eq!(keys(&world, added), &presence);
    assert_eq!(keys(&world, removed), &presence);
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&custom));
    assert_eq!(world.get::<LineRenderer2D>(added), Some(&custom));
    assert!(world.get::<LineRenderer2D>(removed).is_none());
    log.redo(&mut world).unwrap();
    assert!(a.iter().all(|&member| keys(&world, member).is_empty()));
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&original));
    assert!(world.get::<LineRenderer2D>(added).is_none());
    assert_eq!(world.get::<LineRenderer2D>(removed), Some(&original));
}

#[test]
fn prefab_line_renderer_rejects_invalid_geometry_and_rolls_back_batch() {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Lines.prefab.ron".into() };
    let (mut world, a, _) = instantiate_pair(&line_prefab(), source);
    let owner = a[0];
    let original = LineRenderer2D::default();
    let mut log = TransactionLog::default();
    let invalid = LineRenderer2D { points: vec![[100_001.0, 0.0], [0.0, 0.0]], ..original.clone() };
    let ops = batch(vec![name(owner, "Invalid"), set_line(owner, Some(invalid))]);
    assert!(!log.dry_run(&world, &ops).valid);
    assert!(matches!(log.apply(&mut world, ops), Err(TxError::InvalidLineRenderer2D { .. })));
    let ops = batch(vec![name(owner, "Invalid"), set_field(owner, WIDTH, &-1.0_f32)]);
    assert!(!log.dry_run(&world, &ops).valid);
    let error = log.apply(&mut world, ops).unwrap_err();
    assert!(error.to_string().contains("width"), "{error}");
    assert_eq!(world.get::<SceneName>(owner).unwrap().0, "Line");
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&original));
    assert!(keys(&world, owner).is_empty());
    assert_eq!((log.undo_len(), log.redo_len()), (0, 0));
}

#[test]
fn prefab_line_interpolation_and_collision_keep_local_overrides_during_refresh() {
    let original_line = LineRenderer2D::default();
    let original_body = RigidBody2D::default();
    let mut original_particle = ParticleSystem2D::default();
    original_particle.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Entity(11), count: 2 });
    let mut root = record(10, "Authoring fields", "");
    root.line_renderer_2d = Some(original_line.clone());
    root.rigid_body_2d = Some(original_body);
    root.particle_system_2d = Some(original_particle.clone());
    let mut target = record(11, "Sub emitter", "parent_id: Some(10)");
    target.particle_system_2d = Some(ParticleSystem2D { trigger_only: true, ..Default::default() });
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Authoring fields".into(), entities: vec![root, target] };
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Authoring.prefab.ron".into() };
    let (mut world, a, b) = instantiate_pair(&prefab, source.clone());
    let [owner, peer] = [a[0], b[0]];
    let mut log = TransactionLog::default();
    let local_collision = ParticleCollision2D { enabled: true, restitution: 0.75, ..original_particle.collision };
    let mut particle = world.get::<ParticleSystem2D>(owner).unwrap().clone();
    let local_target = particle.sub_emitters.on_collision.unwrap().target;
    let replace_particle = |value| SceneOp::EditParticle2D { entity_bits: owner.to_bits(), edit: ParticleEdit::Replace(Box::new(value)) };
    let invalid_collision = ParticleCollision2D { restitution: 1.25, ..local_collision };
    let invalid = batch(vec![set_field(owner, WIDTH, &0.5_f32), set_field(owner, COLLISION, &invalid_collision)]);
    assert!(!log.dry_run(&world, &invalid).valid);
    let error = log.apply(&mut world, invalid).unwrap_err();
    assert!(error.to_string().contains("collision.restitution"), "{error}");
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&original_line));
    assert_eq!(world.get::<ParticleSystem2D>(owner), Some(&particle));
    assert!(keys(&world, owner).is_empty());
    assert_eq!((log.undo_len(), log.redo_len()), (0, 0));
    particle.collision = local_collision;
    log.apply(&mut world, batch(vec![set_field(owner, WIDTH, &0.5_f32), set_field(owner, INTERPOLATION, &RigidBodyInterpolation2D::Interpolate),
        replace_particle(particle.clone())])).unwrap();
    assert_eq!(keys(&world, owner), &BTreeSet::from([WIDTH.into(), INTERPOLATION.into(), COLLISION.into()]));
    particle.sub_emitters.on_collision.as_mut().unwrap().count = 4;
    one(&mut log, &mut world, replace_particle(particle.clone()));
    let local_keys = BTreeSet::from([WIDTH.into(), INTERPOLATION.into(), COLLISION.into(), COLLISION_SLOT.into()]);
    assert_eq!(keys(&world, owner), &local_keys);
    assert!(keys(&world, peer).is_empty());
    assert_eq!(world.get::<RigidBody2D>(peer), Some(&original_body));

    let updated_line = LineRenderer2D { width: 0.25, color: [0.25, 0.5, 0.75, 1.0], ..original_line };
    let updated_body = RigidBody2D { gravity_scale: 2.0, ..original_body };
    let mut updated_particle = original_particle;
    updated_particle.collision.radius_scale = 2.0;
    updated_particle.sub_emitters.on_collision.as_mut().unwrap().count = 3;
    prefab.entities[0].line_renderer_2d = Some(updated_line.clone());
    prefab.entities[0].rigid_body_2d = Some(updated_body);
    prefab.entities[0].particle_system_2d = Some(updated_particle.clone());
    let mut registry = world.resource_mut::<PrefabSourceRegistry>();
    let state = registry.get(&source).unwrap().state.clone();
    registry.remember(source, state, prefab);
    assert_eq!(reconcile_live_prefabs(&mut world).unwrap().resolved_instances, 2);
    assert_eq!(keys(&world, owner), &local_keys);
    assert!(keys(&world, peer).is_empty());
    let local_line = LineRenderer2D { width: 0.5, ..updated_line.clone() };
    let local_body = RigidBody2D { interpolation: RigidBodyInterpolation2D::Interpolate, ..updated_body };
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&local_line));
    assert_eq!(world.get::<LineRenderer2D>(peer), Some(&updated_line));
    assert_eq!(world.get::<RigidBody2D>(owner), Some(&local_body));
    assert_eq!(world.get::<RigidBody2D>(peer), Some(&updated_body));
    assert_eq!(world.get::<ParticleSystem2D>(owner), Some(&particle));
    let peer_particle = world.get::<ParticleSystem2D>(peer).unwrap();
    assert_eq!(peer_particle.collision, updated_particle.collision);
    assert_eq!(peer_particle.sub_emitters.on_collision.unwrap().count, 3);

    one(&mut log, &mut world, field(owner, COLLISION_SLOT));
    let owner_particle = world.get::<ParticleSystem2D>(owner).unwrap();
    assert_eq!(owner_particle.collision, local_collision);
    assert_eq!(owner_particle.sub_emitters.on_collision, Some(ParticleSubEmitterSlot2D { target: local_target, count: 3 }));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ParticleSystem2D>(owner), Some(&particle));
    log.apply(&mut world, batch(vec![field(owner, COLLISION), field(owner, INTERPOLATION), component(owner, LINE)])).unwrap();
    let reverted_particle = ParticleSystem2D { collision: updated_particle.collision, ..particle.clone() };
    assert_eq!(world.get::<ParticleSystem2D>(owner), Some(&reverted_particle));
    assert_eq!(world.get::<RigidBody2D>(owner), Some(&updated_body));
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&updated_line));
    assert_eq!(keys(&world, owner), &BTreeSet::from([COLLISION_SLOT.into()]));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ParticleSystem2D>(owner), Some(&particle));
    assert_eq!(world.get::<RigidBody2D>(owner), Some(&local_body));
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&local_line));
    assert_eq!(keys(&world, owner), &local_keys);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<ParticleSystem2D>(owner), Some(&reverted_particle));
    assert_eq!(world.get::<RigidBody2D>(owner), Some(&updated_body));
    assert_eq!(world.get::<LineRenderer2D>(owner), Some(&updated_line));
    assert_eq!(keys(&world, owner), &BTreeSet::from([COLLISION_SLOT.into()]));
}
