//! Author: MiYu. Exercise Prefab writeback with the shipped BannerUnit and two live instances.

use bevy_ecs::prelude::*;
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity};
use me_render::SpriteRenderer;
use me_scene::{CanvasComponentEdit, CanvasEntityBinding, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, SceneName, UiCanvas, UiText, capture_scene_document, instantiate_linked_prefab, scene_record_id};
use me_scene::format::SCENE_SCHEMA_VERSION;
use me_scene::prefab_diff::{PrefabDifferenceKind, PrefabFieldValue};
use me_scene::transaction::{PrefabApplyError, PrefabApplyScope, SceneOp, TransactionBatch, TransactionLog, commit_prefab_apply, commit_prefab_apply_with_refresh, preview_prefab_apply, reconcile_live_prefabs_after_apply};
use me_script::model::{ScriptComponents, ScriptSlot};
use serde::Serialize;
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

const SOURCE: &[u8] = include_bytes!("../../../assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron");
const META: &[u8] = include_bytes!("../../../assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron.meta");
const RELATIVE: &str = "assets/Prefabs/BannerUnit.prefab.ron";
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

struct Fixture {
    project: PathBuf,
    path: PathBuf,
    world: World,
    log: TransactionLog,
    left: Vec<Entity>,
    right: Vec<Entity>,
}

impl Fixture {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let project = std::env::temp_dir().join(format!("me-prefab-apply-{}-{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&project).unwrap();
        let path = project.join(RELATIVE);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, SOURCE).unwrap();
        fs::write(AssetMeta::sidecar_path(&path), META).unwrap();
        let prefab: PrefabAsset = ron::de::from_bytes(SOURCE).unwrap();
        let guid = AssetMeta::read(&path, RELATIVE, ImporterKind::Prefab).unwrap().guid;
        let mut world = World::new();
        let source = PrefabSourceRef { guid: Some(guid), path: RELATIVE.into() };
        let left = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::NEG_X * 2.0).unwrap();
        // Resolve the same GUID through an older path hint on the sibling.
        let alias = PrefabSourceRef { guid: Some(guid), path: "assets/OldBanner.prefab.ron".into() };
        let right = instantiate_linked_prefab(&mut world, &prefab, alias, Vec3::X * 2.0).unwrap();
        Self { project, path, world, log: TransactionLog::default(), left, right }
    }

    fn edit(&mut self, op: SceneOp) {
        self.log.apply(&mut self.world, TransactionBatch { label: "Author Prefab override".into(), ops: vec![op] }).unwrap();
    }

    fn field(&mut self, entity: Entity, key: &str, value: impl Serialize) {
        self.edit(SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value: Some(PrefabFieldValue::new(&value).unwrap()) });
    }

    fn disk(&self) -> PrefabAsset { ron::de::from_bytes(&fs::read(&self.path).unwrap()).unwrap() }

    fn keys(&self, entity: Entity) -> Vec<&str> {
        self.world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.iter().map(String::as_str).collect()
    }

    fn check_identity(&self, expected: &PrefabSourceRef) {
        let files = fs::read_dir(self.path.parent().unwrap()).unwrap().count();
        assert_eq!(files, 2, "source directory retains one pair and no staged file");
        assert_eq!(fs::read(AssetMeta::sidecar_path(&self.path)).unwrap(), META);
        let meta = AssetMeta::read(&self.path, RELATIVE, ImporterKind::Prefab).unwrap();
        assert_eq!(Some(meta.guid), expected.guid);
        assert_eq!(self.disk().schema_version, SCENE_SCHEMA_VERSION);
    }

    fn history(&self) -> (usize, usize) { (self.log.undo_len(), self.log.redo_len()) }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.project); }
}

fn field(key: &str) -> PrefabApplyScope { PrefabApplyScope::Field(key.parse().unwrap()) }
fn component(key: &str) -> PrefabApplyScope { PrefabApplyScope::Component(key.parse().unwrap()) }

#[test]
fn sprite_skin_and_ik_apply_remap_each_sibling_and_block_external_targets() {
    use me_render::{SerializedIkTargetBinding, SharedSpriteSkeleton2D, SpriteIk2D, SpriteSkin2D, sprite_skin::SpritePartMember2D};
    use me_scene::{SerializedSpriteIk2D, SerializedSpriteSkin2D, SerializedTwoBoneIkChain2D};
    let mut f = Fixture::new();
    let (left, right) = (f.left[1], f.right[1]);
    let root = scene_record_id(&f.world, f.left[0]).unwrap();
    let member = SpritePartMember2D { group_root_id: root, category_id: 4, part_id: 7 };
    f.edit(SceneOp::SetSharedSpriteSkeleton2D { entity_bits: f.left[0].to_bits(), value: Some(SharedSpriteSkeleton2D {
        library_guid: me_base::AssetGuid([3; 16]), library_path: "assets/Body.spriteparts.ron".into(),
    }) });
    f.edit(SceneOp::SetSpriteSkin2D { entity_bits: left.to_bits(), value: Some(SerializedSpriteSkin2D { shared_member: Some(member), ..Default::default() }) });
    f.edit(SceneOp::SetSpriteIk2D { entity_bits: left.to_bits(), value: Some(SerializedSpriteIk2D::default()) });
    let all = preview_prefab_apply(&mut f.world, &f.project, left, PrefabApplyScope::Instance).unwrap();
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &all).unwrap(), 3);
    assert_eq!(f.disk().entities[1].sprite_skin_2d.as_ref().unwrap().shared_member.unwrap().group_root_id, 10);
    assert_eq!(f.world.get::<SpriteSkin2D>(right).unwrap().shared_member.unwrap().group_root_id, scene_record_id(&f.world, f.right[0]).unwrap());
    assert_eq!(f.world.get::<SharedSpriteSkeleton2D>(f.left[0]), f.world.get::<SharedSpriteSkeleton2D>(f.right[0]));

    let solvers = "sprite_ik_2d.solvers";
    let chain = |id| vec![SerializedTwoBoneIkChain2D { id: 19, target: SerializedIkTargetBinding::Entity(id), ..Default::default() }];
    f.field(right, "sprite_ik_2d.weight", 0.3_f32);
    f.field(left, solvers, chain(scene_record_id(&f.world, f.left[2]).unwrap()));
    let plan = preview_prefab_apply(&mut f.world, &f.project, left, field(solvers)).unwrap();
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &plan).unwrap(), 1);
    let saved = f.disk().entities[1].sprite_ik_2d.clone().unwrap();
    assert_eq!((saved.solvers, saved.next_solver_id), (chain(12), 20));
    let peer = f.world.get::<SpriteIk2D>(right).unwrap();
    assert_eq!((peer.weight, peer.next_solver_id, peer.solvers[0].target.resolve_target(&f.world)), (0.3, 20, Some(f.right[2])));
    assert_eq!(f.keys(right), ["sprite_ik_2d.weight"]);
    assert!(f.keys(left).is_empty());

    let before = fs::read(&f.path).unwrap();
    f.field(left, solvers, chain(scene_record_id(&f.world, f.right[2]).unwrap()));
    assert!(matches!(preview_prefab_apply(&mut f.world, &f.project, left, field(solvers)), Err(PrefabApplyError::Unsupported(_))));
    assert_eq!(fs::read(&f.path).unwrap(), before);
    assert_eq!(f.keys(left), [solvers]);
    f.check_identity(plan.source());
}

#[test]
fn field_then_component_preserve_sibling_overrides_and_inherit_other_keys() {
    let mut f = Fixture::new();
    let (left, right) = (f.left[1], f.right[1]);
    f.field(left, "sprite.color", RED);
    f.field(left, "sprite.order_in_layer", 5i16);
    f.field(left, "sprite.flip_x", true);
    f.field(left, "active", false);
    f.field(right, "sprite.color", GREEN);
    let before_history = f.history();
    let color = preview_prefab_apply(&mut f.world, &f.project, left, field("sprite.color")).unwrap();
    assert_eq!(color.source_version(), SCENE_SCHEMA_VERSION);
    assert_eq!(color.items().len(), 1);
    assert_eq!(color.items()[0].source_entity_id, 11);
    assert_eq!(color.items()[0].before.as_ref().unwrap().decode::<[f32; 4]>().unwrap(), BLUE);
    assert_eq!(color.items()[0].after.as_ref().unwrap().decode::<[f32; 4]>().unwrap(), RED);
    assert_eq!(color.impact().siblings_with_retained_overrides, 1);
    assert_eq!(fs::read(&f.path).unwrap(), SOURCE, "preview is read-only");
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &color).unwrap(), 1);
    assert_eq!(f.keys(left), ["active", "sprite.flip_x", "sprite.order_in_layer"]);
    assert_eq!(f.keys(right), ["sprite.color"]);
    let disk = f.disk();
    let sprite = disk.entities[1].sprite.as_ref().unwrap();
    assert_eq!((sprite.color, sprite.order_in_layer, sprite.flip_x), (RED, 0, false));
    assert_eq!(f.world.get::<SpriteRenderer>(right).unwrap().color, GREEN);

    let sprite = preview_prefab_apply(&mut f.world, &f.project, left, component("sprite")).unwrap();
    assert_eq!(sprite.items().iter().map(|item| item.field.as_str()).collect::<Vec<_>>(), ["sprite.flip_x", "sprite.order_in_layer"]);
    assert_eq!(sprite.impact().updated_siblings, 1);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &sprite).unwrap(), 2);
    assert_eq!(f.keys(left), ["active"]);
    assert_eq!(f.keys(right), ["sprite.color"]);
    let right_sprite = f.world.get::<SpriteRenderer>(right).unwrap();
    assert_eq!((right_sprite.color, right_sprite.order_in_layer, right_sprite.flip_x), (GREEN, 5, true));
    f.check_identity(sprite.source());
    assert_eq!(f.history(), before_history);
}

#[test]
fn component_add_and_remove_reconcile_presence_and_report_discarded_sibling_keys() {
    let mut f = Fixture::new();
    let (left, right) = (f.left[4], f.right[4]);
    f.edit(SceneOp::SetCanvasComponent { entity_bits: left.to_bits(), component: Box::new(CanvasComponentEdit::Text(Some(UiText { text: "Added".into(), ..UiText::default() }))) });
    let added = preview_prefab_apply(&mut f.world, &f.project, left, component("ui_text")).unwrap();
    assert_eq!(added.items()[0].kind, PrefabDifferenceKind::AddedComponent);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &added).unwrap(), 1);
    assert_eq!(f.world.get::<UiText>(right).unwrap().text, "Added");
    f.field(right, "ui_text.text", "Sibling override");
    f.edit(SceneOp::SetCanvasComponent { entity_bits: left.to_bits(), component: Box::new(CanvasComponentEdit::Text(None)) });
    let removed = preview_prefab_apply(&mut f.world, &f.project, left, component("ui_text")).unwrap();
    assert_eq!(removed.items()[0].kind, PrefabDifferenceKind::RemovedComponent);
    assert_eq!(removed.impact().removed_sibling_overrides, [(scene_record_id(&f.world, right).unwrap(), "ui_text.text".into())]);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &removed).unwrap(), 1);
    assert!(f.world.get::<UiText>(left).is_none() && f.world.get::<UiText>(right).is_none());
    assert!(f.keys(left).is_empty() && f.keys(right).is_empty());
    f.check_identity(removed.source());
}

#[test]
fn canvas_renderer_apply_and_revert_keep_independent_overrides() {
    use me_scene::CanvasRendererSettings;

    let mut f = Fixture::new();
    let (left, right) = (f.left[4], f.right[4]);
    let edit = |entity: Entity, settings| SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(),
        component: Box::new(CanvasComponentEdit::CanvasRenderer(settings)),
    };
    let defaults = CanvasRendererSettings::default();
    f.edit(edit(left, Some(defaults)));
    assert_eq!(f.keys(left), ["canvas_renderer"]);
    let add = preview_prefab_apply(&mut f.world, &f.project, left, component("canvas_renderer")).unwrap();
    assert_eq!(add.items()[0].kind, PrefabDifferenceKind::AddedComponent);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &add).unwrap(), 1);
    assert_eq!(f.world.get::<CanvasRendererSettings>(right), Some(&defaults));

    let visible = CanvasRendererSettings { cull_transparent_mesh: false, ..defaults };
    let unmasked = CanvasRendererSettings { maskable: false, ..defaults };
    let both = CanvasRendererSettings { maskable: false, ..visible };
    f.edit(edit(left, Some(visible)));
    f.edit(edit(right, Some(unmasked)));
    let apply = preview_prefab_apply(&mut f.world, &f.project, left, field("canvas_renderer.cull_transparent_mesh")).unwrap();
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &apply).unwrap(), 1);
    assert_eq!(f.disk().entities[4].canvas_renderer, Some(visible));
    assert!(f.keys(left).is_empty());
    assert_eq!(f.keys(right), ["canvas_renderer.maskable"]);
    assert_eq!(f.world.get::<CanvasRendererSettings>(right), Some(&both));

    f.edit(SceneOp::RevertPrefabField { entity_bits: right.to_bits(), field_key: "canvas_renderer.maskable".into() });
    assert_eq!(f.world.get::<CanvasRendererSettings>(right), Some(&visible));
    assert!(f.keys(right).is_empty());
    f.log.undo(&mut f.world).unwrap();
    assert_eq!(f.world.get::<CanvasRendererSettings>(right), Some(&both));
    assert_eq!(f.keys(right), ["canvas_renderer.maskable"]);

    f.edit(edit(left, None));
    let remove = preview_prefab_apply(&mut f.world, &f.project, left, component("canvas_renderer")).unwrap();
    assert_eq!(remove.items()[0].kind, PrefabDifferenceKind::RemovedComponent);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &remove).unwrap(), 1);
    assert!(f.disk().entities[4].canvas_renderer.is_none());
    assert!(f.world.get::<CanvasRendererSettings>(right).is_none());
    assert!(f.keys(right).is_empty());
}

#[test]
fn whole_instance_applies_internal_refs_and_protects_scene_attachments_and_root() {
    let mut f = Fixture::new();
    let left_root = f.left[0];
    f.field(left_root, "name", "Placed Left");
    f.field(left_root, "transform.scale", [1.5f32, 1.5, 1.0]);
    f.field(f.left[1], "sprite.color", RED);
    let own_peer = scene_record_id(&f.world, f.left[2]).unwrap();
    f.field(f.left[3], "ui_canvas.first_selected", CanvasEntityBinding::Entity(own_peer));
    let attachment = f.world.spawn((LocalTransform::default(), ParentEntity(left_root), SceneName("Scene only".into()))).id();
    let preview = preview_prefab_apply(&mut f.world, &f.project, left_root, PrefabApplyScope::Instance).unwrap();
    assert_eq!(preview.instance_name(), "Placed Left");
    assert_eq!(preview.items().len(), 3);
    assert_eq!(preview.kept(), ["Root placement and name", "1 attached scene object(s)"]);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &preview).unwrap(), 3);
    assert_eq!(f.world.get::<SceneName>(left_root).unwrap().0, "Placed Left");
    assert_eq!(f.world.get::<LocalTransform>(left_root).unwrap().translation, [-2.0, 0.0, 0.0]);
    assert_eq!(f.world.get::<ParentEntity>(attachment).unwrap().0, left_root);
    assert_eq!(scene_record_id(&f.world, attachment), None);
    assert_eq!(f.keys(left_root), ["name"]);
    assert_eq!(f.world.get::<LocalTransform>(f.right[0]).unwrap().scale, [1.5, 1.5, 1.0]);
    assert_eq!(f.world.get::<SpriteRenderer>(f.right[1]).unwrap().color, RED);
    assert_eq!(f.world.get::<UiCanvas>(f.left[3]).unwrap().first_selected.target(), Some(f.left[2]));
    assert_eq!(f.world.get::<UiCanvas>(f.right[3]).unwrap().first_selected.target(), Some(f.right[2]));
    let disk = f.disk();
    assert_eq!(disk.entities[0].name, "BannerUnit");
    assert_eq!(disk.entities[0].translation, [0.0; 3]);
    assert_eq!(disk.entities[3].ui_canvas.as_ref().unwrap().first_selected, CanvasEntityBinding::Entity(12));
    assert_eq!(disk.entities.len(), 5);
    f.check_identity(preview.source());
}

#[test]
fn changed_source_override_and_external_reference_leave_scene_and_source_intact() {
    let mut f = Fixture::new();
    let left = f.left[1];
    f.field(left, "sprite.color", RED);
    let snapshot = preview_prefab_apply(&mut f.world, &f.project, left, field("sprite.color")).unwrap();
    let mut changed = SOURCE.to_vec();
    changed.extend_from_slice(b"\n// external edit\n");
    fs::write(&f.path, &changed).unwrap();
    let before = capture_scene_document(&mut f.world, "");
    let history = f.history();
    assert!(matches!(commit_prefab_apply(&mut f.world, &f.project, &snapshot), Err(PrefabApplyError::Changed)));
    assert_eq!(capture_scene_document(&mut f.world, ""), before);
    assert_eq!(f.history(), history);
    assert_eq!(fs::read(&f.path).unwrap(), changed);

    let review = preview_prefab_apply(&mut f.world, &f.project, left, field("sprite.color")).unwrap();
    f.field(left, "sprite.color", GREEN);
    let before = capture_scene_document(&mut f.world, "");
    assert!(matches!(commit_prefab_apply(&mut f.world, &f.project, &review), Err(PrefabApplyError::Changed)));
    assert_eq!(capture_scene_document(&mut f.world, ""), before);
    assert_eq!(fs::read(&f.path).unwrap(), changed);

    let foreign = scene_record_id(&f.world, f.right[4]).unwrap();
    f.field(f.left[3], "ui_canvas.first_selected", CanvasEntityBinding::Entity(foreign));
    let before = capture_scene_document(&mut f.world, "");
    let error = preview_prefab_apply(&mut f.world, &f.project, left, PrefabApplyScope::Instance).unwrap_err();
    assert!(error.to_string().contains("ui_canvas.first_selected"));
    assert_eq!(capture_scene_document(&mut f.world, ""), before);
    assert_eq!(fs::read(&f.path).unwrap(), changed);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&f.path)).unwrap(), META);
}

#[test]
fn write_failure_preserves_pair_and_instances_and_retry_applies_once() {
    let mut f = Fixture::new();
    let left = f.left[1];
    f.field(left, "sprite.color", RED);
    let preview = preview_prefab_apply(&mut f.world, &f.project, left, field("sprite.color")).unwrap();
    let before = capture_scene_document(&mut f.world, "");
    let history = f.history();
    let release = prevent_write(&f.path);
    let error = commit_prefab_apply(&mut f.world, &f.project, &preview).unwrap_err();
    release();
    assert!(matches!(error, PrefabApplyError::File { ref path, .. } if path == RELATIVE));
    assert_eq!(capture_scene_document(&mut f.world, ""), before);
    assert_eq!(f.history(), history);
    assert_eq!(fs::read(&f.path).unwrap(), SOURCE);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&f.path)).unwrap(), META);
    assert_eq!(fs::read_dir(f.path.parent().unwrap()).unwrap().count(), 2);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &preview).unwrap(), 1);
    assert!(matches!(commit_prefab_apply(&mut f.world, &f.project, &preview), Err(PrefabApplyError::Changed)));
    assert_eq!(f.world.get::<SpriteRenderer>(f.right[1]).unwrap().color, RED);
    f.check_identity(preview.source());
}

#[test]
fn moved_source_requires_review_and_keeps_its_guid() {
    let mut f = Fixture::new();
    let left = f.left[1];
    f.field(left, "sprite.color", RED);
    let preview = preview_prefab_apply(&mut f.world, &f.project, left, field("sprite.color")).unwrap();
    let moved = f.path.with_file_name("Renamed.prefab.ron");
    fs::rename(&f.path, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&f.path), AssetMeta::sidecar_path(&moved)).unwrap();
    let before = capture_scene_document(&mut f.world, "");
    assert!(matches!(commit_prefab_apply(&mut f.world, &f.project, &preview), Err(PrefabApplyError::Changed)));
    assert_eq!(capture_scene_document(&mut f.world, ""), before);
    assert_eq!(fs::read(&moved).unwrap(), SOURCE);
    assert!(!f.path.exists());
    let review = preview_prefab_apply(&mut f.world, &f.project, left, field("sprite.color")).unwrap();
    assert_eq!(review.source().path, "assets/Prefabs/Renamed.prefab.ron");
    assert_eq!(review.source().guid, preview.source().guid);
    assert_eq!(commit_prefab_apply(&mut f.world, &f.project, &review).unwrap(), 1);
    f.path = moved;
    f.check_identity(review.source());
    assert_eq!(f.world.get::<SpriteRenderer>(f.right[1]).unwrap().color, RED);
}

#[test]
fn rescan_consumes_the_applied_script_slot_and_keeps_a_distinct_sibling_slot() {
    let mut f = Fixture::new();
    let (left, right) = (f.left[1], f.right[1]);
    for (owner, path) in [(left, "assets/Applied.js"), (right, "assets/Sibling.js")] {
        let after = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: path.into(), ..Default::default() }], 2);
        f.edit(SceneOp::SetScripts { entity_bits: owner.to_bits(), before: ScriptComponents::default(), after });
    }
    let confirmed = preview_prefab_apply(&mut f.world, &f.project, left, component("scripts.1")).unwrap();
    let written = commit_prefab_apply_with_refresh(&mut f.world, &f.project, &confirmed, || Err("refresh failed".into())).unwrap();
    assert_eq!(written.refresh_error.as_deref(), Some("refresh failed"));
    assert_eq!(f.keys(left), ["scripts.1"]);
    assert_eq!(f.keys(right), ["scripts.1"]);
    let pair = (fs::read(&f.path).unwrap(), fs::read(AssetMeta::sidecar_path(&f.path)).unwrap());
    let history = f.history();
    f.world.resource_mut::<PrefabSourceRegistry>().reload(&f.project).unwrap();
    reconcile_live_prefabs_after_apply(&mut f.world, &confirmed).unwrap();
    let left_slots = &f.world.get::<ScriptComponents>(left).unwrap().slots;
    assert_eq!(left_slots.len(), 1);
    assert_eq!((left_slots[0].slot_id, left_slots[0].script_path.as_str()), (1, "assets/Applied.js"));
    assert!(f.keys(left).is_empty());
    let right_slots = &f.world.get::<ScriptComponents>(right).unwrap().slots;
    assert!(right_slots.iter().any(|slot| slot.slot_id == 1 && slot.script_path == "assets/Applied.js"));
    assert!(right_slots.iter().any(|slot| slot.slot_id != 1 && slot.script_path == "assets/Sibling.js"));
    assert_eq!(right_slots.len(), 2);
    assert_eq!(f.history(), history);
    assert_eq!((fs::read(&f.path).unwrap(), fs::read(AssetMeta::sidecar_path(&f.path)).unwrap()), pair);
}

#[cfg(windows)]
fn prevent_write(path: &Path) -> impl FnOnce() {
    use std::os::windows::fs::OpenOptionsExt;
    let handle = fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap();
    move || drop(handle)
}

#[cfg(not(windows))]
fn prevent_write(path: &Path) -> impl FnOnce() {
    let previous = fs::metadata(path).unwrap().permissions();
    let mut readonly = previous.clone();
    readonly.set_readonly(true);
    fs::set_permissions(path, readonly).unwrap();
    move || fs::set_permissions(path, previous).unwrap()
}

#[path = "prefab_apply/variants.rs"]
mod variants;
