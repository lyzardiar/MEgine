use super::*;
use crate::{AssetMeta, ImporterKind};
use std::{fs, path::{Path, PathBuf}};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("me-sprite-rig-test-{}", crate::file::unique_name()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn root(&self) -> &Path { &self.0 }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn check_error(error: SpriteRigError, code: SpriteRigFaultCode, joint: Option<u32>, vertex: Option<usize>) {
    assert_eq!((error.code(), error.joint_id(), error.vertex_index()), (code, joint, vertex), "{error}");
}

#[test]
fn two_joint_arm_matches_spec_and_inverse_bind_order() {
    let spec = include_str!("../../../../docs/designs/sprite-skinning-2d.md");
    let example = spec.split_once("### 2.5").unwrap().1;
    let fence = "```";
    let ron = example.split_once(&format!("{fence}ron")).unwrap().1.split_once(fence).unwrap().0;
    let asset: SpriteRig2DAsset = ron::from_str(ron).unwrap();
    asset.validate().unwrap();
    let mut template = SpriteRig2DAsset::default();
    template.mesh.source_sprite_guid = asset.mesh.source_sprite_guid;
    template.mesh.source_sprite_path.clone_from(&asset.mesh.source_sprite_path);
    template.mesh.source_sprite_slice_id = asset.mesh.source_sprite_slice_id;
    assert_eq!(template, asset);
    assert_eq!(asset.mesh.vertices[4].local_uv(asset.mesh.reference_size_px), [0.5, 1.0]);
    let inverse_binds = asset.skeleton.inverse_bind_matrices().unwrap();
    assert_eq!(inverse_binds[0], Mat4::IDENTITY);
    assert_eq!(inverse_binds[1].w_axis.truncate().to_array(), [-1.0, 0.0, 0.0]);
    let encoded = ron::to_string(&asset).unwrap();
    assert!(encoded.contains("influences:["));
    assert_eq!(ron::from_str::<SpriteRig2DAsset>(&encoded).unwrap(), asset);
    let tuple = ron::to_string(&asset.mesh.vertices[0].influences).unwrap();
    let first = ron::from_str::<SkinVertex2D>(&format!("(pos_px:(0.0,0.0),influences:{tuple})")).unwrap();
    assert_eq!(first, asset.mesh.vertices[0]);
    let slot = "(joint_id:0,weight:0.0)";
    for slots in [format!("[{slot}]"), format!("[{slot},{slot},{slot},{slot},{slot}]")] {
        assert!(ron::from_str::<SkinVertex2D>(&format!("(pos_px:(0.0,0.0),influences:{slots})")).is_err());
    }
}

#[test]
fn topology_singular_bind_and_geometry_report_locations() {
    use SpriteRigFaultCode::*;
    let valid = SpriteRig2DAsset::default();
    let mut asset = valid.clone();
    asset.skeleton.joints.swap(0, 1);
    check_error(asset.validate().unwrap_err(), RigInvalid, Some(2), None);
    asset = valid.clone();
    asset.skeleton.joints[0].parent_id = Some(2);
    check_error(asset.validate().unwrap_err(), RigInvalid, Some(1), None);
    asset = valid.clone();
    asset.skeleton.joints[1].name = " Root ".into();
    check_error(asset.validate().unwrap_err(), RigInvalid, Some(2), None);
    asset = valid.clone();
    asset.skeleton.joints[1].bind_pose.scale = [1e-6, 10.0];
    check_error(asset.validate().unwrap_err(), SingularBindPose, Some(2), None);
    asset = valid.clone();
    asset.skeleton.joints[0].bind_pose.scale = [0.01, 0.01];
    asset.skeleton.joints[1].bind_pose.scale = [0.001, 0.001];
    check_error(asset.validate().unwrap_err(), SingularBindPose, Some(2), None);
    asset = valid.clone();
    asset.skeleton.joints[1].bind_pose.rotation_deg = f32::INFINITY;
    check_error(asset.validate().unwrap_err(), RigInvalid, Some(2), None);
    asset = valid.clone();
    asset.mesh.vertices[3].pos_px[0] = f32::NAN;
    check_error(asset.validate().unwrap_err(), RigInvalid, None, Some(3));
    asset = valid.clone();
    asset.mesh.vertices[2].uv_norm = Some([1.01, 0.0]);
    check_error(asset.validate().unwrap_err(), RigInvalid, None, Some(2));
    asset = valid.clone();
    asset.mesh.indices[1] = 0;
    check_error(asset.validate().unwrap_err(), RigInvalid, None, Some(0));
    asset.mesh.indices[1] = 6;
    check_error(asset.validate().unwrap_err(), RigInvalid, None, Some(6));
}

#[test]
fn invalid_weights_cannot_be_normalized_and_leave_the_draft_intact() {
    use SpriteRigFaultCode::InvalidWeights;
    let slot = |joint_id, weight| BoneWeight2D { joint_id, weight };
    for (slots, joint_id) in [
        ([slot(1, 0.5), slot(999, 0.5)], Some(999)),
        ([slot(1, 0.5), slot(1, 0.5)], Some(1)),
        ([slot(1, 1.5), slot(2, -0.5)], Some(2)),
        ([slot(1, 1.0), slot(2, f32::INFINITY)], Some(2)),
        ([slot(1, 1.0), slot(0, 0.5)], None),
        ([slot(0, 0.0), slot(0, 0.0)], None),
    ] {
        let mut asset = SpriteRig2DAsset::default();
        asset.mesh.vertices[1].influences[0].weight = 1.1;
        asset.mesh.vertices[1].influences[1].weight = 0.5;
        asset.mesh.vertices[4].influences[..2].copy_from_slice(&slots);
        check_error(asset.normalize_weights().unwrap_err(), InvalidWeights, joint_id, Some(4));
        assert_eq!(asset.mesh.vertices[1].influences[0].weight, 1.1);
    }
}

#[test]
fn author_normalize_repairs_drift_that_save_and_load_reject() {
    let project = Project::new();
    let mut asset = SpriteRig2DAsset::default();
    let source = asset.create(project.root(), "assets/Arm.spriterig.ron").unwrap();
    let original = fs::read(&source.path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&source.path);
    let meta = fs::read(&sidecar).unwrap();
    asset.mesh.vertices[1].influences[0].weight = 0.8;
    asset.mesh.vertices[1].influences[1].weight = 0.8;
    check_error(asset.update(project.root(), &source.relative, source.meta.guid).unwrap_err(), SpriteRigFaultCode::InvalidWeights, None, Some(1));
    assert_eq!(fs::read(&source.path).unwrap(), original);

    fs::write(&source.path, ron::to_string(&asset).unwrap()).unwrap();
    let index = SpriteRigAssetIndex::scan(project.root()).unwrap();
    check_error(index.load(source.meta.guid, "").unwrap_err(), SpriteRigFaultCode::InvalidWeights, None, Some(1));
    let mut draft = SpriteRig2DAsset::read_draft(&source.path).unwrap();
    draft.normalize_weights().unwrap();
    assert_eq!(draft.mesh.vertices[1].influences[0].weight, 0.5);
    assert_eq!(draft.mesh.vertices[1].influences[1].weight, 0.5);
    draft.update(project.root(), &source.relative, source.meta.guid).unwrap();
    assert_eq!(index.load(source.meta.guid, "").unwrap(), draft);
    assert_eq!(fs::read(sidecar).unwrap(), meta);
}

#[test]
fn loading_normalizes_only_legal_rounding_and_preserves_the_author_bytes() {
    let project = Project::new();
    let mut asset = SpriteRig2DAsset::default();
    let path = project.root().join("assets/Drift.spriterig.ron");
    asset.mesh.vertices[0].influences[0].weight = 0.99;
    asset.mesh.vertices[1].influences[0].weight = 0.51;
    asset.mesh.vertices[2].influences[0].weight = 1.01;
    asset.mesh.vertices[2].influences[3].joint_id = 2;
    asset.skeleton.add_joint("Third".into(), Some(1), JointPose2D::default()).unwrap();
    asset.skeleton.add_joint("Fourth".into(), Some(2), JointPose2D::default()).unwrap();
    asset.mesh.vertices[4].influences = [0.348_126_08, 0.488_790_1, 0.005_130_049, 0.151_953_77].map(|weight| BoneWeight2D { joint_id: 0, weight });
    for (index, slot) in asset.mesh.vertices[4].influences.iter_mut().enumerate() { slot.joint_id = index as u32 + 1; }
    let text = ron::to_string(&asset).unwrap();
    fs::write(&path, &text).unwrap();
    check_error(asset.validate().unwrap_err(), SpriteRigFaultCode::InvalidWeights, Some(2), Some(2));
    let loaded = SpriteRig2DAsset::load(&path).unwrap();
    loaded.validate().unwrap();
    assert_eq!(loaded.mesh.vertices[0].influences[0].weight, 1.0);
    assert_eq!(loaded.mesh.vertices[1].influences.iter().map(|slot| slot.weight).sum::<f32>(), 1.0);
    assert_eq!(loaded.mesh.vertices[2].influences[0].weight, 1.0);
    assert_eq!(loaded.mesh.vertices[2].influences[3], BoneWeight2D::default());
    assert_eq!(loaded.mesh.vertices[4].influences.iter().map(|slot| slot.weight).sum::<f32>(), 1.0);
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
fn joint_ids_are_not_reused_after_delete_save_or_reload() {
    let project = Project::new();
    let mut asset = SpriteRig2DAsset::default();
    let source = asset.create(project.root(), "assets/Arm.spriterig.ron").unwrap();
    assert_eq!(asset.remove_joint(1).unwrap_err().joint_id(), Some(1));
    assert_eq!(asset.remove_joint(2).unwrap_err().vertex_index(), Some(1));
    let first = asset.skeleton.add_joint("Third".into(), Some(1), JointPose2D::default()).unwrap();
    assert_eq!(first, 3);
    let old = asset.clone();
    asset.remove_joint(first).unwrap();
    let next = asset.skeleton.add_joint("Third".into(), Some(1), JointPose2D::default()).unwrap();
    assert_eq!(next, 4);
    asset.update(project.root(), &source.relative, source.meta.guid).unwrap();
    assert_eq!(old.update(project.root(), &source.relative, source.meta.guid).unwrap_err().code(), SpriteRigFaultCode::RigInvalid);
    let mut persisted = SpriteRigAssetIndex::scan(project.root()).unwrap().load(source.meta.guid, "").unwrap();
    persisted.skeleton.joints[2].id = first;
    check_error(persisted.update(project.root(), "", source.meta.guid).unwrap_err(), SpriteRigFaultCode::RigInvalid, Some(first), None);
    assert_eq!(persisted.skeleton.add_joint("Fifth".into(), None, JointPose2D::default()).unwrap(), 5);
    persisted.skeleton.next_joint_id = u32::MAX;
    assert!(persisted.skeleton.add_joint("Overflow".into(), None, JointPose2D::default()).is_err());
}

#[test]
fn guid_relocation_ignores_hints_and_unrelated_broken_rigs() {
    let project = Project::new();
    let asset = SpriteRig2DAsset::default();
    let old = asset.create(project.root(), "assets/Arm.spriterig.ron").unwrap();
    let broken = asset.create(project.root(), "assets/Broken.spriterig.ron").unwrap();
    fs::write(&broken.path, "this rig is broken").unwrap();
    let relocated = project.root().join("assets/Renamed.spriterig.ron");
    fs::rename(&old.path, &relocated).unwrap();
    let moved_meta = AssetMeta::sidecar_path(&relocated);
    fs::rename(AssetMeta::sidecar_path(&old.path), &moved_meta).unwrap();
    let saved_sidecar = fs::read(&moved_meta).unwrap();
    let replacement = asset.create(project.root(), &old.relative).unwrap();
    assert_ne!(old.meta.guid, replacement.meta.guid);
    assert_eq!(old.meta.importer, ImporterKind::SpriteRig2D);

    let index = SpriteRigAssetIndex::scan(project.root()).unwrap();
    assert_eq!(index.resolve(old.meta.guid, &old.relative).unwrap().path, relocated);
    assert_eq!(index.load(old.meta.guid, "../../invalid-hint").unwrap(), asset);
    check_error(index.load(broken.meta.guid, "").unwrap_err(), SpriteRigFaultCode::RigInvalid, None, None);
    check_error(index.load(AssetGuid::ZERO, &old.relative).unwrap_err(), SpriteRigFaultCode::RigMissing, None, None);
    asset.update(project.root(), &old.relative, old.meta.guid).unwrap();
    assert_eq!(fs::read(&moved_meta).unwrap(), saved_sidecar);
    assert!(asset.create(project.root(), &old.relative).is_err());

    let duplicate = project.root().join("assets/Copy.spriterig.ron");
    fs::copy(&relocated, &duplicate).unwrap();
    fs::copy(&moved_meta, AssetMeta::sidecar_path(&duplicate)).unwrap();
    let duplicated = SpriteRigAssetIndex::scan(project.root()).unwrap();
    check_error(duplicated.load(old.meta.guid, "").unwrap_err(), SpriteRigFaultCode::RigInvalid, None, None);
    fs::remove_file(relocated).unwrap();
    check_error(index.load(old.meta.guid, "").unwrap_err(), SpriteRigFaultCode::RigMissing, None, None);
}

#[test]
fn create_preserves_existing_orphan_sidecar() {
    let project = Project::new();
    let path = project.root().join("assets/Arm.spriterig.ron");
    let sidecar = AssetMeta::sidecar_path(&path);
    fs::write(&sidecar, b"original metadata").unwrap();
    assert!(SpriteRig2DAsset::default().create(project.root(), "assets/Arm.spriterig.ron").is_err());
    assert!(!path.exists());
    assert_eq!(fs::read(sidecar).unwrap(), b"original metadata");
}

#[test]
fn concurrent_saves_cannot_roll_back_the_joint_cursor() {
    let project = Project::new();
    let mut older = SpriteRig2DAsset::default();
    let source = older.create(project.root(), "assets/Arm.spriterig.ron").unwrap();
    older.skeleton.add_joint("Third".into(), None, JointPose2D::default()).unwrap();
    let mut newer = older.clone();
    newer.skeleton.add_joint("Fourth".into(), None, JointPose2D::default()).unwrap();
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let earlier = scope.spawn(|| {
            barrier.wait();
            older.update(project.root(), &source.relative, source.meta.guid)
        });
        barrier.wait();
        newer.update(project.root(), &source.relative, source.meta.guid).unwrap();
        let _ = earlier.join().unwrap();
    });
    let loaded = SpriteRigAssetIndex::scan(project.root()).unwrap().load(source.meta.guid, "").unwrap();
    assert_eq!(loaded.skeleton.next_joint_id, 5);
}
