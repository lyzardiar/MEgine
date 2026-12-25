use super::*;
use crate::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationPlugin2D, AnimationRuntime2D, RuntimeAnimationTarget2D};
use crate::{PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab, scene_record_id};
use me_app::{App, CorePlugin};
use me_asset::sprite_rig::SpriteRig2DAsset;
use me_base::{AssetGuid, Vec3};

const BADGE: SpritePartSlot2D = SpritePartSlot2D { group_root_id: 7, category_id: 10 };
const SLEEVE: SpritePartSlot2D = SpritePartSlot2D { group_root_id: 7, category_id: 20 };

fn fixture_part(slice: u32) -> Part {
    let mut asset: SpriteRig2DAsset = ron::from_str(include_str!("../../../../assets/sprite-skinning-2d/Rigs/TwoJointArm.spriterig.ron")).unwrap();
    asset.mesh.source_sprite_slice_id = slice;
    if slice == 6 {
        asset.mesh.reference_size_px[1] *= 2;
        for vertex in &mut asset.mesh.vertices { vertex.pos_px[1] *= 2.0; }
    }
    let sprite = SpriteReference { guid: Some(asset.mesh.source_sprite_guid), path: asset.mesh.source_sprite_path.clone(), slice_id: slice };
    Part { rig: ResolvedSpriteRig2D::from_shared_part(asset).unwrap(), sprite, bind_origin: [1.0, 0.0] }
}

fn member(world: &mut World, root: Entity, slot: SpritePartSlot2D, id: u64, part_id: u32) -> Entity {
    world.spawn((SceneRecordId(id), ParentEntity(root), SpriteRenderer::default(), SpriteSkin2D {
        shared_member: Some(me_render::sprite_skin::SpritePartMember2D { group_root_id: slot.group_root_id, category_id: slot.category_id, part_id }),
        ..Default::default()
    })).id()
}

fn fixture() -> (App, Entity, Entity, Entity, AssetGuid) {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(me_render::RenderPlugin).add_plugin(AnimationPlugin2D);
    let guid = AssetGuid::from_hash(b"shared test catalog");
    let root = app.world.spawn((SceneRecordId(7), SharedSpriteSkeleton2D { library_guid: guid, library_path: String::new() })).id();
    let badge = member(&mut app.world, root, BADGE, 8, 101);
    let sleeve = member(&mut app.world, root, SLEEVE, 9, 201);
    (app, root, badge, sleeve, guid)
}

fn load(world: &mut World, guid: AssetGuid) {
    let badge = fixture_part(5);
    let bind_poses = badge.rig.asset().skeleton.joints.iter().map(|joint| (joint.id, joint.bind_pose)).collect();
    SpritePartRuntime2D::load_with(world, true, None, |_| BTreeMap::from([(guid, Ok(Arc::new(Catalog {
        bind_poses,
        parts: BTreeMap::from([
            (10, BTreeMap::from([(101, Ok(badge))])),
            (20, BTreeMap::from([(201, Ok(fixture_part(5))), (202, Ok(fixture_part(6))),
                (203, Err(SpritePartFault2D::BoneAssetMismatch)), (204, Err(SpritePartFault2D::MissingSlice("test slice".into()))),
                (205, Err(SpritePartFault2D::InvalidWeights("test weight".into())))])),
        ]),
    })))]));
}

#[test]
fn sprite_part_fixed_queue_freezes_until_step_and_deduplicates_rejections() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    load(&mut app.world, guid);
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = "assets/sprite-skinning-2d/Animations/ArmBend.anim2d.ron";
    let meta = me_asset::AssetMeta::read(&project.join(path), path, me_asset::ImporterKind::Animation2DClip).unwrap();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(me_anim::anim2d::ClipRef { guid: meta.guid, path: path.into() });
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(root)));
    app.world.entity_mut(root).insert(player);
    let assets = AnimationAssets2D::load(&mut app.world, &project).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_eq!(app.world.resource::<SpritePartRuntime2D>().matrix_evaluations(7), Some(1));
    for _ in 0..14 { app.tick_fixed_once(); }
    for (category, part) in [(20, 202), (20, 101), (20, 201), (20, 202), (20, 202), (20, 101), (10, 101), (99, 101)] {
        assert!(SpritePartRuntime2D::enqueue(&mut app.world, 7, category, part));
    }
    AnimationRuntime2D::refresh(&mut app.world);
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.status(SLEEVE).unwrap().pending_part_id, Some(101));
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 201);
    assert!(runtime.rejections().is_empty());

    assert_eq!(app.world.resource::<AnimationRuntime2D>().frame(root).unwrap().tick, Some(14.0));
    app.tick_fixed_once();
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.matrix_evaluations(7), Some(16));
    assert_eq!(runtime.frame(BADGE).unwrap().part_id, 101);
    assert_eq!(runtime.frame(SLEEVE).unwrap().sprite.slice_id, 6);
    assert_eq!(runtime.rejections().iter().map(|item| item.reason.clone()).collect::<Vec<_>>(), [SpritePartFault2D::UnknownPart, SpritePartFault2D::UnknownCategory]);
    let draw = |entity| &app.world.get::<SharedSpriteDraw2D>(entity).unwrap().0;
    assert!(Arc::ptr_eq(&draw(badge).shared.as_ref().unwrap().matrices, &draw(sleeve).shared.as_ref().unwrap().matrices));
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let sleeve_draw = scene.sprites.iter().find(|item| item.entity == sleeve).unwrap();
    let geometry = sleeve_draw.evaluate_skin(me_render::SpriteTexture { texture_size: [16; 2], rect_px: [0, 0, 16, 16], pivot: [0.0, 0.5],
        pixels_per_unit: 8.0, ..Default::default() }).unwrap();
    let sin45 = std::f32::consts::FRAC_1_SQRT_2;
    assert!(geometry.vertices[2].world_position.distance(Vec3::new(1.0 + sin45, 3.0 * sin45, 0.0)) < 0.001);
    assert_eq!(sleeve_draw.sprite_slice_id, 6);
    assert_eq!(geometry.vertices[2].uv_norm, [1.0, 0.0]);
    for invalid in [101, 203, 204, 205] { assert!(SpritePartRuntime2D::enqueue(&mut app.world, 7, 20, invalid)); }
    app.tick_fixed_once();
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 202);
    assert_eq!(runtime.rejections().len(), 5);
    assert!(SpritePartRuntime2D::enqueue(&mut app.world, 7, 20, 201));
    AnimationRuntime2D::stop(&mut app.world);
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.status(SLEEVE).unwrap().pending_part_id, None);
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 201);
    assert!(runtime.rejections().is_empty());
}

#[test]
fn sprite_part_requests_from_fixed_callbacks_wait_for_next_step() {
    let (mut app, _, _, _, guid) = fixture();
    load(&mut app.world, guid);
    AnimationRuntime2D::begin(&mut app.world, AnimationAssets2D::default());
    let mut queued = false;
    app.add_systems(me_app::Stage::FixedUpdate, (move |world: &mut World| {
        if !std::mem::replace(&mut queued, true) { assert!(SpritePartRuntime2D::enqueue(world, 7, 20, 202)); }
    }).in_set(me_script::ScriptFixedUpdate));

    app.tick_fixed_once();
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 201);
    assert_eq!(runtime.status(SLEEVE).unwrap().pending_part_id, Some(202));
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<SpritePartRuntime2D>().frame(SLEEVE).unwrap().part_id, 202);
}

#[test]
fn sprite_part_invalid_author_member_draws_own_sprite_and_leaves_other_member_skinned() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    app.world.get_mut::<SpriteSkin2D>(sleeve).unwrap().shared_member.as_mut().unwrap().part_id = 203;
    let fallback = AssetGuid::from_hash(b"fallback");
    let mut sprite = app.world.get_mut::<SpriteRenderer>(sleeve).unwrap();
    sprite.sprite_guid = Some(fallback);
    sprite.sprite_slice_id = 17;
    sprite.flip_x = true;
    sprite.color = [0.25, 0.5, 0.75, 1.0];
    sprite.order_in_layer = 12;
    load(&mut app.world, guid);
    app.tick_edit_only();
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let draw = scene.sprites.iter().find(|item| item.entity == sleeve).unwrap();
    assert_eq!((draw.sprite_guid, draw.sprite_slice_id, draw.sort_key.1), (Some(fallback), 17, 12));
    assert!(draw.flip_x && draw.skin.is_none());
    assert_eq!(draw.color, [0.25, 0.5, 0.75, 1.0]);
    assert!(app.world.get::<SharedSpriteDraw2D>(badge).is_some());
    assert_eq!(app.world.resource::<SpritePartRuntime2D>().binding_faults()[0].reason, SpritePartFault2D::BoneAssetMismatch);

    let duplicate = member(&mut app.world, root, SLEEVE, 11, 201);
    load(&mut app.world, guid);
    assert!(app.world.get::<SharedSpriteDraw2D>(duplicate).is_none());
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.binding_faults().len(), 2);
    assert!(runtime.binding_faults().iter().all(|fault| fault.reason == SpritePartFault2D::DuplicateCategory));
}

#[test]
fn sprite_part_tracks_keep_color_and_deduplicate_ignored_member_drivers() {
    use crate::animation_2d::{AnimationFaultKind2D, sample_animation_preview_2d};
    use me_anim::anim2d::{AnimationClip2D, Key2D, SpriteFrameRef, Track2D, TrackKind2D, TrackProperty2D};

    let (mut app, root, _, sleeve, guid) = fixture();
    load(&mut app.world, guid);
    let (mut clip, _) = AnimationClip2D::from_ron(include_str!("../../../../assets/sprite-skinning-2d/Animations/ArmBend.anim2d.ron")).unwrap();
    for mut track in clip.tracks.clone() {
        track.slot = 2;
        clip.tracks.push(track);
    }
    let missing = SpriteFrameRef { sprite_guid: AssetGuid::from_hash(b"ignored source"), sprite_path: String::new(), sprite_slice_id: 9 };
    clip.tracks.push(Track2D { slot: 2, kind: TrackKind2D::SpriteFrame { keys: vec![Key2D { tick: 0, value: missing }] } });
    clip.tracks.push(Track2D { slot: 2, kind: TrackKind2D::SpriteRgb { interpolation: me_anim::CurveInterpMode::Linear,
        keys: vec![Key2D { tick: 0, value: [0.25, 0.5, 0.75] }] } });
    let mut player = AnimationPlayer2D::default();
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(root)));
    player.set_binding(2, Some(RuntimeAnimationTarget2D::bind(sleeve)));
    app.world.entity_mut(root).insert(player);

    let pose = sample_animation_preview_2d(&app.world, root, guid, &clip, 15.0, &Default::default());
    assert_eq!(pose.diagnostics().len(), 2);
    assert!(pose.diagnostics().iter().all(|item| item.key.kind == AnimationFaultKind2D::SharedSpriteTrackIgnored));
    let member_writes: Vec<_> = pose.writes().iter().filter(|write| write.channel.target == sleeve).map(|write| write.channel.property).collect();
    assert_eq!(member_writes, [TrackProperty2D::SpriteRgb]);
    assert_eq!(pose.writes().iter().filter(|write| write.channel.target == root).count(), 2);
}

fn assert_group_draws(world: &World, groups: &[(Entity, Entity, Entity)]) {
    let runtime = world.resource::<SpritePartRuntime2D>();
    assert!(runtime.binding_faults().is_empty(), "{:?}", runtime.binding_faults());
    let mut group_ids = BTreeSet::new();
    let mut palettes: Vec<&Arc<SpriteSkinMatrices2D>> = Vec::new();
    for &(root, badge, sleeve) in groups {
        let root_id = scene_record_id(world, root).unwrap();
        assert!(group_ids.insert(root_id));
        let mut selections = BTreeSet::new();
        let group_palettes = [badge, sleeve].map(|entity| {
            let binding = world.get::<SpriteSkin2D>(entity).unwrap().shared_member.unwrap();
            assert_eq!(binding.group_root_id, root_id);
            selections.insert((binding.category_id, binding.part_id));
            let draw = world.get::<SharedSpriteDraw2D>(entity).expect("valid member must publish a shared draw");
            &draw.0.shared.as_ref().unwrap().matrices
        });
        assert_eq!(selections, BTreeSet::from([(10, 101), (20, 201)]));
        assert!(Arc::ptr_eq(group_palettes[0], group_palettes[1]));
        assert!(palettes.iter().all(|other| !Arc::ptr_eq(group_palettes[0], other)));
        palettes.push(group_palettes[0]);
    }
}

#[test]
fn sprite_part_copied_groups_draw_independently_after_redo() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    let world = &mut app.world;
    let subtree = capture_scene_subtree(world, root).unwrap();
    let mut log = TransactionLog::default();
    let mut groups = vec![(root, badge, sleeve)];
    for x in [2.0, 4.0] {
        let (_, copied) = log.apply(world, TransactionBatch { label: "Copy shared sprites".into(), ops: vec![
            SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [x, 0.0, 0.0] },
        ] }).unwrap();
        let [root, badge, sleeve] = copied[..] else { panic!("expected one group and two members") };
        groups.push((root, badge, sleeve));
    }
    load(world, guid);
    assert_group_draws(world, &groups);
    let (root, badge, sleeve) = groups.pop().unwrap();
    let old_entities = [root, badge, sleeve];
    let ids = old_entities.map(|entity| scene_record_id(world, entity).unwrap());
    log.undo(world).unwrap();
    assert!(old_entities.iter().all(|&entity| world.get_entity(entity).is_err()));
    load(world, guid);
    assert_group_draws(world, &groups);

    log.redo(world).unwrap();
    let by_id: HashMap<_, _> = world.query::<(Entity, &SceneRecordId)>().iter(world).map(|(entity, id)| (id.0, entity)).collect();
    let [root, badge, sleeve] = ids.map(|id| by_id[&id]);
    assert_ne!([root, badge, sleeve], old_entities);
    groups.push((root, badge, sleeve));
    load(world, guid);
    assert_group_draws(world, &groups);
}

#[test]
fn sprite_part_raw_and_linked_prefabs_draw_independently() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    let world = &mut app.world;
    let prefab = capture_prefab_subtree(world, root).unwrap().prefab;
    let source = PrefabSourceRef { guid: None, path: "assets/SharedSprites.prefab.ron".into() };
    let mut groups = vec![(root, badge, sleeve)];
    for x in [2.0, 4.0] {
        let raw = crate::format::instantiate_prefab_with_map(world, &prefab, Vec3::X * x, &[]);
        groups.push((raw[&7], raw[&8], raw[&9]));
        let linked = instantiate_linked_prefab(world, &prefab, source.clone(), Vec3::NEG_X * x).unwrap();
        let [root, badge, sleeve] = linked[..] else { panic!("expected one group and two linked members") };
        groups.push((root, badge, sleeve));
    }
    load(world, guid);
    assert_group_draws(world, &groups);
}

#[test]
fn sprite_part_cross_world_paste_isolates_a_missing_root_from_a_matching_id() {
    let (mut author, _, _, sleeve, _) = fixture();
    let subtree = capture_scene_subtree(&mut author.world, sleeve).unwrap();
    let (mut destination, root, badge, sleeve, guid) = fixture();
    let world = &mut destination.world;
    let (_, copied) = TransactionLog::default().apply(world, TransactionBatch { label: "Paste shared sprite outside its world".into(), ops: vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: Some(root), root_offset: [0.0, 0.0, 0.0] },
    ] }).unwrap();
    let [pasted] = copied[..] else { panic!("expected one pasted member") };
    assert_eq!(world.get::<ParentEntity>(pasted), Some(&ParentEntity(root)));
    let binding = world.get::<SpriteSkin2D>(pasted).unwrap().shared_member.unwrap();
    assert_ne!(binding.group_root_id, SLEEVE.group_root_id);
    assert_eq!((binding.category_id, binding.part_id), (SLEEVE.category_id, 201));

    load(world, guid);
    assert!(world.get::<SharedSpriteDraw2D>(pasted).is_none());
    for entity in [badge, sleeve] { assert!(world.get::<SharedSpriteDraw2D>(entity).is_some()); }
    let faults = world.resource::<SpritePartRuntime2D>().binding_faults();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].member_id, scene_record_id(world, pasted).unwrap());
    assert_eq!(faults[0].reason, SpritePartFault2D::GroupMissing);
}

#[test]
fn sprite_part_prefabs_reject_external_group_roots() {
    let (mut app, root, _, sleeve, _) = fixture();
    let world = &mut app.world;
    assert!(capture_prefab_subtree(world, sleeve).is_err());
    let mut prefab = capture_prefab_subtree(world, root).unwrap().prefab;
    let external_root_id = 1000;
    let library = world.get::<SharedSpriteSkeleton2D>(root).unwrap().clone();
    world.spawn((SceneRecordId(external_root_id), library));
    let row = prefab.entities.iter_mut().find(|row| row.stable_id == 9).unwrap();
    row.sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap().group_root_id = external_root_id;
    let count = world.entities().count_spawned();
    assert!(crate::format::instantiate_prefab_with_map(world, &prefab, Vec3::ZERO, &[]).is_empty());
    let source = PrefabSourceRef { guid: None, path: "assets/ExternalGroup.prefab.ron".into() };
    assert!(instantiate_linked_prefab(world, &prefab, source, Vec3::ZERO).is_err());
    assert_eq!(world.entities().count_spawned(), count);
}

fn paste(tree: crate::SceneSubtree, parent: Option<Entity>) -> SceneOp {
    SceneOp::PasteSubtree { subtree: Box::new(tree), parent, root_offset: [0.0; 3] }
}

fn group_id(world: &World, member: Entity) -> u64 {
    world.get::<SpriteSkin2D>(member).unwrap().shared_member.unwrap().group_root_id
}

#[test]
fn sprite_part_outside_or_disabled_member_cannot_steal_a_live_slot() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    let world = &mut app.world;
    let other = world.spawn(me_ecs::LocalTransform::IDENTITY).id();
    let subtree = capture_scene_subtree(world, sleeve).unwrap();
    let (_, copied) = TransactionLog::default().apply(world, TransactionBatch { label: "Copy part".into(), ops: vec![
        paste(subtree.clone(), Some(other)), paste(subtree, Some(root)),
    ] }).unwrap();
    assert_ne!(group_id(world, copied[0]), 7);
    assert_eq!(group_id(world, copied[1]), 7);
    world.get_mut::<SpriteSkin2D>(copied[1]).unwrap().enabled = false;
    // Old serialized scenes may still contain a live root outside the member's ancestry.
    world.get_mut::<SpriteSkin2D>(copied[0]).unwrap().shared_member.as_mut().unwrap().group_root_id = 7;
    load(world, guid);
    for entity in [badge, sleeve] { assert!(world.get::<SharedSpriteDraw2D>(entity).is_some()); }
    let faults = world.resource::<SpritePartRuntime2D>().binding_faults();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].reason, SpritePartFault2D::OutsideGroup);
}

#[test]
fn sprite_part_mixed_paste_redo_retains_orphan_ids_and_rejects_collisions() {
    let (mut source, root, _, sleeve, _) = fixture();
    let group = capture_scene_subtree(&mut source.world, root).unwrap();
    let member = capture_scene_subtree(&mut source.world, sleeve).unwrap();
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let (_, pasted) = log.apply(&mut world, TransactionBatch { label: "Copy group and detached parts".into(), ops: vec![
        paste(member.clone(), None), paste(group, None), paste(member, None),
    ] }).unwrap();
    let orphan = group_id(&world, pasted[0]);
    assert_ne!(orphan, group_id(&world, pasted[4]));
    assert_eq!(group_id(&world, pasted[2]), scene_record_id(&world, pasted[1]).unwrap());
    assert!(pasted.iter().all(|&entity| scene_record_id(&world, entity) != Some(orphan)));
    let saved = crate::capture_scene_document(&mut world, "Copies");
    let expected = crate::format::document_fingerprint(&saved).unwrap();
    log.undo(&mut world).unwrap();
    assert!(pasted.iter().all(|&entity| world.get_entity(entity).is_err()));
    assert!(crate::capture_scene_document(&mut world, "Copies").entities.is_empty());
    let blocker = world.spawn((me_ecs::LocalTransform::IDENTITY, SceneRecordId(orphan))).id();
    let count = world.entities().count_spawned();
    assert!(log.redo(&mut world).is_err());
    assert_eq!(world.entities().count_spawned(), count);
    assert_eq!(scene_record_id(&world, blocker), Some(orphan));
    assert_eq!(log.redo_len(), 1);
    world.despawn(blocker);
    log.redo(&mut world).unwrap();
    assert_eq!(crate::format::document_fingerprint(&crate::capture_scene_document(&mut world, "Copies")).unwrap(), expected);
    let restored = crate::format::try_restore_scene_snapshot(&mut world, &saved).unwrap();
    assert!(!restored.contains_key(&orphan));
    assert_eq!(crate::format::document_fingerprint(&crate::capture_scene_document(&mut world, "Copies")).unwrap(), expected);
}

#[test]
fn sprite_part_missing_root_stays_missing_after_assignment_and_same_world_replacement() {
    let (mut app, root, _, sleeve, _) = fixture();
    let world = &mut app.world;
    let subtree = capture_scene_subtree(world, sleeve).unwrap();
    let snapshot = crate::capture_scene_snapshot(world, "Replacement");
    let restored = crate::format::try_restore_scene_snapshot(world, &snapshot).unwrap();
    let replacement = restored[&root.to_bits()];
    assert_ne!(root, replacement);
    let (_, pasted) = TransactionLog::default().apply(world, TransactionBatch { label: "Paste after restore".into(), ops: vec![paste(subtree, Some(replacement))] }).unwrap();
    assert_ne!(group_id(world, pasted[0]), 7);
    let unassigned = world.spawn(me_ecs::LocalTransform::IDENTITY).id();
    let missing = unassigned.to_bits();
    world.get_mut::<SpriteSkin2D>(pasted[0]).unwrap().shared_member.as_mut().unwrap().group_root_id = missing;
    let scene = crate::capture_scene_document(world, "Save");
    assert_ne!(scene_record_id(world, unassigned), Some(missing));
    assert!(!scene.entities.iter().any(|row| row.stable_id == missing));
}

#[test]
fn sprite_part_snapshot_prefab_and_duplicate_ids_respect_both_key_spaces() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    let world = &mut app.world;
    let mut scene = crate::capture_scene_snapshot(world, "Snapshot");
    let prefab = crate::PrefabAsset { schema_version: scene.schema_version, name: scene.name.clone(), entities: scene.entities.clone() };
    let raw = crate::format::instantiate_prefab_with_map(world, &prefab, Vec3::ZERO, &[]);
    let linked = instantiate_linked_prefab(world, &prefab, PrefabSourceRef { guid: None, path: "assets/Snapshot.prefab.ron".into() }, Vec3::ZERO).unwrap();
    load(world, guid);
    assert_group_draws(world, &[(root, badge, sleeve), (raw[&root.to_bits()], raw[&badge.to_bits()], raw[&sleeve.to_bits()]), (linked[0], linked[1], linked[2])]);
    let count = world.entities().count_spawned();
    let first = scene.entities[0].clone();
    scene.entities[1].snapshot_record_id = first.snapshot_record_id;
    assert!(crate::format::try_restore_scene_snapshot(world, &scene).is_err());
    scene.entities[1].snapshot_record_id = Some(10);
    scene.entities[1].stable_id = first.stable_id;
    assert!(crate::format::try_restore_scene_snapshot(world, &scene).is_err());
    assert_eq!(world.entities().count_spawned(), count);
}
