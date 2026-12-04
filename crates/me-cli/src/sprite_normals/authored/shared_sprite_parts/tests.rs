use crate::{audio_mixer_pack::AudioMixerPack, build_cmd::build_project, cook::cook_project};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpritePart2D, SpriteParts2DAsset, SpritePartsAssetIndex, SpriteRig2DAsset, SpriteSkeleton2DAsset};
use me_project::StagingDir;
use me_scene::{SceneAsset, load_scene_bin, load_scene_ron, save_scene_ron};
use std::{fs, path::Path};

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const LIBRARY: &str = "assets/Sleeves.spriteparts.ron";
const SKELETON: &str = "assets/Arm.spriteskeleton.ron";

fn write_asset(root: &Path, path: &str, value: &impl serde::Serialize, importer: ImporterKind) -> AssetMeta {
    fs::write(root.join(path), ron::to_string(value).unwrap()).unwrap();
    let meta = AssetMeta::for_path(path, importer);
    meta.write(&root.join(path)).unwrap();
    meta
}

#[test]
fn shared_sprite_parts_cook_rejects_unused_bad_parts_and_stages_valid_backup() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_74f56238");
    fs::create_dir_all(&base).unwrap();
    let temp = StagingDir::new(&base).unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    let rig = SpriteRig2DAsset::default();
    let skeleton = SpriteSkeleton2DAsset { version: 1, skeleton: rig.skeleton };
    let skeleton_meta = write_asset(&project, SKELETON, &skeleton, ImporterKind::SpriteSkeleton2D);
    let other = write_asset(&project, "assets/Identical.spriteskeleton.ron", &skeleton, ImporterKind::SpriteSkeleton2D);
    let mut library = SpriteParts2DAsset { version: 1, skeleton_guid: skeleton_meta.guid, skeleton_path: "assets/OldArm.spriteskeleton.ron".into(),
        next_category_id: 19, categories: Vec::new() };
    assert_eq!(library.add_category("Deleted".into()).unwrap(), 19);
    library.categories.clear();
    assert_eq!(library.add_category("Sleeve".into()).unwrap(), 20);
    let category = &mut library.categories[0];
    category.next_part_id = 200;
    let template = SpritePart2D { id: 0, name: "Deleted".into(), skeleton_guid: skeleton_meta.guid, bind_origin: [1.0, 0.0], mesh: rig.mesh };
    assert_eq!(category.add_part(template.clone()).unwrap(), 200);
    category.parts.clear();
    for (id, relative) in [(201, "assets/Cyan.png"), (202, "assets/Amber.png")] {
        let path = project.join(relative);
        image::RgbaImage::from_pixel(16, 8, image::Rgba([255; 4])).save(&path).unwrap();
        let meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
        meta.write(&path).unwrap();
        let mut part = template.clone();
        part.name = relative.into();
        part.mesh.source_sprite_guid = meta.guid;
        part.mesh.source_sprite_path = "assets/Stale.png".into();
        assert_eq!(category.add_part(part).unwrap(), id);
    }
    let library_meta = write_asset(&project, LIBRARY, &library, ImporterKind::SpriteParts2D);
    let scene_path = project.join(SCENE);
    let scene_meta = AssetMeta::for_path(SCENE, ImporterKind::Scene);
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version: 50, name: "Swap", entities: [
        (stable_id: 100, name: "Arm", tag: "", parent_id: None, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0), shared_sprite_skeleton_2d: Some((library_guid: {}))),
        (stable_id: 101, name: "Sleeve", tag: "", parent_id: Some(100), translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0), sprite: Some(()), sprite_skin_2d: Some((shared_member: Some((group_root_id: 100, category_id: 20, part_id: 201))))),
    ])"#, ron::to_string(&library_meta.guid).unwrap())).unwrap();
    save_scene_ron(&scene_path, &scene).unwrap();
    scene_meta.write(&scene_path).unwrap();

    let bad_cook = |edit: fn(&mut SpritePart2D), expected: &str| {
        let mut bad = library.clone();
        edit(&mut bad.categories[0].parts[1]);
        fs::write(project.join(LIBRARY), ron::to_string(&bad).unwrap()).unwrap();
        let error = cook_project(&project, false).unwrap_err();
        assert!(error.contains("part #202") && error.contains(expected), "{error}");
    };
    let mut mismatched = library.clone();
    mismatched.categories[0].parts[1].skeleton_guid = other.guid;
    fs::write(project.join(LIBRARY), ron::to_string(&mismatched).unwrap()).unwrap();
    let error = cook_project(&project, false).unwrap_err();
    assert!(error.contains("part #202") && error.contains("does not match library skeleton"), "{error}");
    bad_cook(|part| part.mesh.source_sprite_slice_id = 999, "999");
    bad_cook(|part| part.mesh.vertices[0].influences[0].weight = -0.5, "nonnegative");
    fs::write(project.join(LIBRARY), ron::to_string(&library).unwrap()).unwrap();

    let binding = scene.entities[1].sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap();
    binding.part_id = 999;
    save_scene_ron(&scene_path, &scene).unwrap();
    assert!(cook_project(&project, false).unwrap_err().contains("unknown part #999"));
    let binding = scene.entities[1].sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap();
    binding.part_id = 201;
    binding.category_id = 999;
    save_scene_ron(&scene_path, &scene).unwrap();
    assert!(cook_project(&project, false).unwrap_err().contains("unknown category #999"));
    scene.entities[1].sprite_skin_2d.as_mut().unwrap().shared_member.as_mut().unwrap().category_id = 20;
    let mut duplicate = scene.entities[1].clone();
    duplicate.stable_id = 102;
    scene.entities.push(duplicate);
    save_scene_ron(&scene_path, &scene).unwrap();
    assert!(cook_project(&project, false).unwrap_err().contains("duplicate member category #20"));
    scene.entities.pop();
    save_scene_ron(&scene_path, &scene).unwrap();

    let output = temp.path().join("staged");
    build_project(&project, &output, AudioMixerPack::preflight(&project).unwrap()).unwrap();
    let bin = output.join(SCENE).with_extension("bin");
    assert!(fs::read(&bin).unwrap().starts_with(format!("MSCENE{:02}", me_scene::SCENE_SCHEMA_VERSION).as_bytes()));
    assert_eq!(load_scene_bin(&bin).unwrap(), load_scene_ron(&scene_path).unwrap());
    assert_eq!(AssetMeta::read(&output.join(SCENE), SCENE, ImporterKind::Scene).unwrap().guid, scene_meta.guid);
    let index = SpritePartsAssetIndex::scan(&output).unwrap();
    let (_, staged_library) = index.load_library(library_meta.guid, "").unwrap();
    let (_, staged_skeleton) = index.load_skeleton(skeleton_meta.guid, "").unwrap();
    assert_eq!(staged_library, library);
    assert_eq!(staged_skeleton, skeleton);
    let sprites = SpriteAssetIndex::scan(&output).unwrap();
    for (id, expected) in [(201, "assets/Cyan.png"), (202, "assets/Amber.png")] {
        let part = staged_library.category(20).unwrap().part(id).unwrap();
        assert_eq!(part.validate(skeleton_meta.guid, &staged_skeleton.skeleton, &sprites).unwrap().relative, expected);
    }

    let old_backup = project.join("assets/Amber.png");
    let new_backup = project.join("assets/MovedAmber.png");
    fs::rename(&old_backup, &new_backup).unwrap();
    fs::rename(AssetMeta::sidecar_path(&old_backup), AssetMeta::sidecar_path(&new_backup)).unwrap();
    build_project(&project, &output, AudioMixerPack::preflight(&project).unwrap()).unwrap();
    assert!(!output.join("assets/Amber.png").exists());
    assert!(!output.join("assets/Amber.png.meta").exists());
    let sprites = SpriteAssetIndex::scan(&output).unwrap();
    let part = staged_library.category(20).unwrap().part(202).unwrap();
    assert_eq!(part.validate(skeleton_meta.guid, &staged_skeleton.skeleton, &sprites).unwrap().relative, "assets/MovedAmber.png");
}
