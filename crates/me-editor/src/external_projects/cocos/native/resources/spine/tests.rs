use super::*;
use crate::external_projects::cocos::native;
use image::Rgba;
use std::{ffi::OsString, fs};

const UUID: &str = "00000000-0000-4000-8000-000000000567";

fn selection(animation: &str) -> Value {
    json!({
        "path":format!("actors/figure/{animation}"),"uuid":UUID,
        "animation":animation,"fps":2,"size":[12,8],
        "center":[10,5],"pixelsPerUnit":2
    })
}

#[test]
fn serialized_spine_outside_resources_needs_an_alias_and_the_full_catalog_path() {
    let mut clip: ScriptSpineClip = serde_json::from_value(selection("Move")).unwrap();
    let asset = "assets/ui/actors/figure.json";
    assert!(clip.matches_source("assets/resources/actors/figure.json"));
    assert!(!clip.matches_source(asset));
    clip.path = "assets/ui/actors/figure/Move".into();
    assert!(!clip.matches_source(asset));
    clip.alias = Some("actors/figure/Move".into());
    assert!(clip.matches_source(asset));
    assert!(!clip.matches_source("assets/other/actors/figure.json"));
    assert!(!clip.matches_source("assets/ui/actors/figure.skel"));
    assert!(!clip.matches_source("assets/resources/actors/figure.json"));
    clip.path = "outside/figure/Move".into();
    assert!(!clip.matches_source("outside/figure.json"));
}

#[test]
fn script_spine_clips_validate_canvas_selection_and_page_limits() {
    let good = selection("Move");
    let valid = |items: Value| {
        validate_spine(
            &serde_json::from_value::<Vec<ScriptSpineClip>>(items).unwrap(),
            &[],
        )
        .is_ok()
    };
    assert!(valid(json!([good])));
    assert!(!valid(json!([good, good])));
    let mut portrait = good.clone();
    portrait["poseOnly"] = json!(true);
    portrait["alias"] = json!("icons/figure");
    assert!(valid(json!([good, portrait])));
    for alias in ["../parent", "a//b", "icons/./hero", "icons\\hero", "icons/hero:", "ACTORS/FIGURE/MOVE"] {
        portrait["alias"] = json!(alias);
        assert!(!valid(json!([good, portrait])), "{alias}");
    }
    for (field, bad) in [
        ("fps", json!(0)),
        ("fps", json!(61)),
        ("size", json!([0, 8])),
        ("size", json!([1025, 8])),
        ("pixelsPerUnit", json!(0)),
        ("path", json!("../actors/figure/Move")),
        ("animation", json!("Other")),
        ("uuid", json!(format!("{UUID}@tex"))),
        ("skin", json!("")),
    ] {
        let mut entry = good.clone();
        entry[field] = bad;
        assert!(!valid(json!([entry])), "{field}");
    }
    let clips: Vec<ScriptSpineClip> = serde_json::from_value(json!([good])).unwrap();
    let taken = ScriptSprite {
        path: "actors/figure/move/000".into(),
        source: None,
        uuid: format!("{UUID}@some"),
        atlas: true,
        preserve_original: false,
    };
    assert!(validate_spine(&clips, &[taken]).is_err());
    for size in [[1, 1], [1024, 1024], [192, 96], [257, 193]] {
        let layout = pages(size, 361);
        assert_eq!(layout.iter().map(|p| p.2).sum::<usize>(), 361);
        for ([w, h], columns, count) in layout {
            assert!(w <= PAGE_EDGE && h <= PAGE_EDGE);
            assert_eq!(w, columns * (size[0] + 2));
            assert!(columns * (h / (size[1] + 2)) >= count as u32);
        }
    }
}

fn write_figure(root: &Path) -> (Rgba<u8>, Rgba<u8>) {
    let dir = root.join("assets/resources/actors");
    fs::create_dir_all(&dir).unwrap();
    let animation = json!({
        "bones":{"root":{"translate":[{},{"time":1,"x":2}]}},
        "slots":{"hat":{"attachment":[{"time":0.5,"name":null}]}}
    });
    let skeleton = json!({
        "skeleton":{"spine":"3.8.99"},
        "bones":[{"name":"root","x":10,"y":5}],
        "slots":[{"name":"body","bone":"root","attachment":"body"},
                 {"name":"hat","bone":"root","attachment":"hat"}],
        "skins":[{"name":"default","attachments":{
            "body":{"body":{"width":2,"height":2}},
            "hat":{"hat":{"width":2,"height":2,"y":1}}
        }}],
        "animations":{
            "Move":animation,"Once":animation,"Invalid":{"events":[{"name":"trigger"}]},
            "Flip":{"slots":{"hat":{"attachment":[{"time":0.5},{"time":1,"name":"hat"}]}}},
            "Bad":{"bones":false,"slots":{"hat":{"attachment":[{"time":1}]}}}
        }
    });
    fs::write(dir.join("figure.json"), skeleton.to_string()).unwrap();
    fs::write(
        dir.join("figure.json.meta"),
        json!({"importer":"spine-data","uuid":UUID}).to_string(),
    )
    .unwrap();
    let mut atlas = String::from(
        "figure.png\nsize: 2,1\nformat: RGBA8888\nfilter: Nearest,Nearest\nrepeat: none\n",
    );
    for (x, name) in ["body", "hat"].into_iter().enumerate() {
        atlas.push_str(&format!(
            "{name}\nrotate: false\nxy: {x},0\nsize: 1,1\norig: 1,1\noffset: 0,0\nindex: -1\n"
        ));
    }
    fs::write(dir.join("figure.atlas"), atlas).unwrap();
    let red = Rgba([255, 0, 0, 255]);
    let green = Rgba([0, 255, 0, 255]);
    RgbaImage::from_fn(2, 1, |x, _| if x == 0 { red } else { green })
        .save(dir.join("figure.png"))
        .unwrap();
    (red, green)
}

#[test]
fn replace_setup_pose_is_opt_in_per_skeleton_and_needs_a_resolved_display() {
    use sha2::{Digest, Sha256};
    let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    native::tests::fixture(&root);
    write_figure(&root);
    let source = root.join("assets/Menu.prefab");
    let mut prefab = serde_json::from_slice::<Value>(&fs::read(&source).unwrap()).unwrap();
    prefab[1]["_components"].as_array_mut().unwrap().push(json!({"__id__":6}));
    prefab.as_array_mut().unwrap().push(json!({
        "__type__":"sp.Skeleton","node":{"__id__":1},"_skeletonData":{"__uuid__":UUID},
        "defaultSkin":"default","defaultAnimation":"<None>","loop":true
    }));
    fs::write(&source, prefab.to_string()).unwrap();
    let digest = Sha256::digest(fs::read(source).unwrap());
    let recipe = temp.path().join("selection.meimport.json");
    let spec = json!({"schemaVersion":1, "documents":["assets/Menu.prefab"],
        "scriptSpineClips":[selection("Move")],"ports":["ui.json"]});
    fs::write(&recipe, spec.to_string()).unwrap();
    let run = |name: &str, views: Value| {
        let out = temp.path().join(name);
        let port = json!({
            "document":"assets/Menu.prefab","sourceSha256":format!("{digest:x}"),"generatedUi":views
        });
        fs::write(temp.path().join("ui.json"), port.to_string()).unwrap();
        let args: Vec<OsString> = vec![
            "--import-cocos".into(), root.clone().into_os_string(),
            "--import-to".into(), out.clone().into_os_string(),
            "--import-recipe".into(), recipe.clone().into_os_string(),
        ];
        let result = native::import(&args);
        if result.is_err() { assert!(!out.exists()); }
        result.map(|_| me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap())
    };
    let mut view = json!({"ownerComponent":6,"replaceSetupPose":true,"nodes":[
        {"key":1,"name":"Display","rect":{},"spriteResource":"actors/figure/Move/000"}
    ]});
    let mut invalid = view.clone();
    invalid["ownerComponent"] = json!(3);
    assert!(run("WrongOwner", json!([invalid])).err().unwrap().contains("sp.Skeleton"));
    invalid = view.clone();
    invalid["nodes"][0].as_object_mut().unwrap().remove("spriteResource");
    assert!(run("NoFrame", json!([invalid])).err().unwrap().contains("spriteResource"));
    invalid["nodes"][0]["spriteResource"] = json!("actors/figure/Move/999");
    assert!(run("Missing", json!([invalid])).err().unwrap().contains("Move/999"));
    assert!(run("Conflict", json!([view,view])).err().unwrap().contains("Duplicate"));
    let replacement = run("Replacement", json!([view])).unwrap();
    let images = |scene: &me_scene::SceneAsset| scene.entities.iter().filter(|e| e.ui_image.is_some()).count();
    assert_eq!(images(&replacement), 1);
    assert!(replacement.entities.iter().any(|e| e.name == "Display" && e.ui_image.is_some()));
    view.as_object_mut().unwrap().remove("replaceSetupPose");
    let original = run("Unchanged", json!([view])).unwrap();
    assert_eq!(images(&original), 3);
}

#[test]
fn script_spine_clips_compose_slot_order_motion_and_terminal_frames_without_a_skeleton_node() {
    let artifacts =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E578/spine-script");
    fs::create_dir_all(&artifacts).unwrap();
    let temp = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    let recipe = temp.path().join("selection.meimport.json");
    native::tests::fixture(&root);
    let (red, green) = write_figure(&root);
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(fs::read(root.join("assets/Menu.prefab")).unwrap());
    let author = |frame: Value| {
        let spec = json!({
            "document":"assets/Menu.prefab",
            "sourceSha256":format!("{digest:x}"),
            "generatedUi":[{"ownerComponent":3,"nodes":[frame]}]
        });
        fs::write(temp.path().join("ui.json"), spec.to_string()).unwrap();
    };
    let args: Vec<OsString> = vec![
        "--import-cocos".into(),
        root.into_os_string(),
        "--import-to".into(),
        out.clone().into_os_string(),
        "--import-recipe".into(),
        recipe.clone().into_os_string(),
    ];
    let run = |clips: Value| {
        let spec =
            json!({"schemaVersion":1,"documents":["assets/Menu.prefab"],"scriptSpineClips":clips,"ports":["ui.json"]});
        fs::write(&recipe, spec.to_string()).unwrap();
        native::import(&args)
    };
    let control = json!({
        "key":1,"name":"PreviewActor","rect":{},
        "spriteResource":"actors/figure/Move/001"
    });
    let mut invalid = control.clone();
    invalid["spriteResource"] = json!("actors/figure/Move/999");
    author(invalid.clone());
    let error = run(json!([selection("Move")])).unwrap_err();
    assert!(error.contains("PreviewActor") && error.contains("Move/999"), "{error}");
    assert!(!out.exists());
    invalid["spriteFrame"] = json!({"uuid":"missing"});
    author(invalid);
    let error = run(json!([selection("Move")])).unwrap_err();
    assert!(error.contains("only one"), "{error}");
    assert!(!out.exists());
    author(control);
    let mut wrong = selection("Move");
    wrong["path"] = json!("other/figure/Move");
    for bad in [wrong, selection("Invalid"), selection("Bad")] {
        assert!(run(json!([bad])).is_err());
        assert!(!out.exists());
    }
    let mut once = selection("Once");
    once["loop"] = json!(false);
    let mut portrait = selection("Move");
    portrait["poseOnly"] = json!(true);
    portrait["alias"] = json!("icons/figure");
    run(json!([selection("Move"), once, portrait, selection("Flip")])).unwrap();
    let read =
        |file: &str| serde_json::from_slice::<Value>(&fs::read(out.join(file)).unwrap()).unwrap();
    let map = read(me_project::creator_scripts::RESOURCE_MAP_PATH);
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let entity = scene.entities.iter().find(|e| e.name == "PreviewActor").unwrap();
    let image = entity.ui_image.as_ref().unwrap();
    let frame = &map["actors/figure/Move/001"];
    assert_eq!(frame["spriteGuid"], image.sprite_guid.unwrap().to_string());
    assert_eq!(frame["spritePath"], image.sprite_path);
    assert_eq!(frame["spriteSliceId"], image.sprite_slice_id);
    assert!(!image.raycast_target);
    let settings = read("ProjectSettings/ScriptSprites.json");
    let refs = settings["sprites"].as_array().unwrap();
    assert_eq!(map.as_object().unwrap().len(), 8);
    assert_eq!(refs.len(), 8);
    let portrait = &map["icons/figure/spriteFrame"];
    assert!(refs.contains(portrait));
    assert!(portrait.get("atlas").is_none() && portrait.get("spine").is_none());
    assert_ne!(portrait["spriteGuid"], map["actors/figure/Move/000"]["spriteGuid"]);
    let file = out.join(portrait["spritePath"].as_str().unwrap());
    let thumbnail = image::open(file).unwrap().into_rgba8();
    assert_eq!(thumbnail.dimensions(), (14, 10));
    assert!(refs.iter().all(|item| item.get("spine").is_none()));
    for (path, record) in map.as_object().unwrap() {
        if path == "icons/figure/spriteFrame" { continue; }
        assert_eq!(record["spine"]["fps"], 2);
        assert_eq!(record["spine"]["loop"], !path.contains("/Once/"));
        assert_eq!(record["spine"]["duration"].as_f64(), Some(1.0));
    }
    assert!(map.get("actors/figure/Move/002").is_none());
    let load = |key: &str| {
        let row = &map[format!("actors/figure/{key}")];
        assert_eq!(row["atlas"], true);
        let name = row["spritePath"].as_str().unwrap();
        let path = out.join(name);
        let meta = AssetMeta::read(&path, name, ImporterKind::Sprite).unwrap();
        assert_eq!(meta.sprite.mode, SpriteMode::Multiple);
        assert_eq!(row["spriteGuid"], meta.guid.to_string());
        let id = row["spriteSliceId"].as_u64().unwrap() as u32;
        assert!(refs.iter().any(|r| r.get("atlas").is_none()
            && r["spritePath"] == name
            && r["spriteGuid"] == row["spriteGuid"]
            && r["spriteSliceId"] == id));
        let [x, y, w, h] = meta
            .sprite
            .slices
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .rect_px;
        let image = image::open(path).unwrap().into_rgba8();
        image::imageops::crop_imm(&image, x, y, w, h).to_image()
    };
    let first = load("Move/000");
    assert_eq!(first.dimensions(), (12, 8));
    assert_eq!(first, image::imageops::crop_imm(&thumbnail, 1, 1, 12, 8).to_image());
    assert_eq!(first.get_pixel(4, 2), &green);
    assert_eq!(first.get_pixel(4, 5), &red);
    assert_eq!(first.get_pixel(3, 2), &Rgba([0; 4]));
    let middle = load("Move/001");
    assert_eq!(middle.get_pixel(4, 2), &Rgba([0; 4]));
    assert_eq!(middle.get_pixel(6, 2), &red);
    assert_eq!(first, load("Flip/000"));
    let flipped = load("Flip/001");
    // The stationary body remains visible beneath the hidden hat.
    assert_eq!(first.get_pixel(4, 0), &green);
    assert_eq!(flipped.get_pixel(4, 0), &Rgba([0; 4]));
    assert_eq!(flipped.get_pixel(4, 2), &red);
    assert_eq!(flipped.get_pixel(4, 5), &red);
    assert_eq!(first, load("Once/000"));
    assert_eq!(middle, load("Once/001"));
    assert_eq!(load("Once/002").get_pixel(11, 2), &red);
}

// Optional compatibility check for a local project. No test asset or generated
// atlas is stored in the repository, and all selected poses are checked at once.
#[test]
#[ignore = "set MENGINE_SPINE_PROJECT and MENGINE_SPINE_RECIPE for local portraits"]
fn script_spine_local_recipe_portraits() {
    let project = std::env::var_os("MENGINE_SPINE_PROJECT").unwrap();
    let path = std::env::var_os("MENGINE_SPINE_RECIPE").unwrap();
    let recipe: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let clips: Vec<ScriptSpineClip> =
        serde_json::from_value(recipe["scriptSpineClips"].clone()).unwrap();
    validate_spine(&clips, &[]).unwrap();
    let catalog = native::catalog::Catalog::open(Path::new(&project), None).unwrap();
    let mut tested = 0;
    let mut errors = Vec::new();
    for clip in clips.iter().filter(|clip| clip.pose_only) {
        let result = clip.sample(&catalog).and_then(|(_, poses)| {
            assert_eq!(poses.len(), 1);
            poses.render(0, clip.size, clip.center, clip.pixels_per_unit)
        });
        match result {
            Ok(frame) => {
                let visible = frame.pixels().filter(|p| p[3] != 0).count();
                if visible == 0 {
                    errors.push(clip.diagnostic("empty portrait".into()));
                }
                eprintln!("{}: {} visible pixels", clip.resource(), visible);
            }
            Err(err) => errors.push(format!("{}: {err}", clip.resource())),
        }
        tested += 1;
    }
    assert!(tested > 0);
    assert!(errors.is_empty(), "{} of {tested} failed\n{}", errors.len(), errors.join("\n"));
}
