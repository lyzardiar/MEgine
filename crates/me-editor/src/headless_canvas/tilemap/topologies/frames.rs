use super::{PACK, RED, Replay, SCENE, Value, VerifyResult, copy_fixture, hash, json, open};
use me_asset::{SpriteAssetIndex, SpriteAtlasCatalog, SpriteKey, bake_sprite_atlases};
use me_ecs::LocalTransform;
use me_ui::UiRect;
use std::{fs, path::Path};

type Samples = &'static [([u32; 2], [u8; 3])];
const DEFAULT: Samples = &[
    ([160, 82], [255, 0, 0]), ([144, 90], [0, 0, 255]), ([176, 90], [0, 255, 0]), ([160, 98], [255, 255, 0]),
    ([138, 58], [255, 0, 0]), ([152, 58], [255, 136, 0]), ([134, 66], [255, 0, 0]), ([120, 66], [0, 255, 255]),
    ([186, 66], [255, 0, 0]), ([200, 66], [0, 255, 255]), ([112, 106], [255, 255, 255]), ([224, 98], [0, 255, 0]),
];
const MOVES: [(&str, [f32; 2], Samples); 3] = [
    ("far", [-16., -8.5], &[([160, 90], [0, 255, 255])]),
    ("north", [-16.5, 8.25], &[([174, 86], [255, 0, 0]), ([162, 86], [0, 255, 255])]),
    ("corner", [0., 15.5], &[([152, 90], [0, 255, 255]), ([168, 90], [255, 136, 0])]),
];

pub(super) fn capture(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    let output = replay.output.parent().unwrap().to_owned();
    open(replay, SCENE)?;
    let mut errors = Vec::new();
    frame(replay, &output, report, "default", DEFAULT, false, &mut errors)?;
    fallback_project(replay, &output, "default")?;
    let camera = replay.ui.entity("MainCamera2D");
    for (name, [x, y], samples) in MOVES {
        replay.ui.app.world.get_mut::<LocalTransform>(camera).unwrap().translation = [x, y, 10.];
        replay.ui.app.tick_edit_only();
        frame(replay, &output, report, name, samples, true, &mut errors)?;
        let project = output.join("cases").join(name).join("project");
        copy_fixture(&replay.root().join(PACK), &project.join(PACK))?;
        let mut scene = me_scene::load_scene_ron(&project.join(SCENE))?;
        scene.entities.iter_mut().find(|record| record.name == "MainCamera2D").unwrap().translation = [x, y, 10.];
        me_scene::save_scene_ron(&project.join(SCENE), &scene)?;
        fallback_project(replay, &output, name)?;
    }
    if report.get("stroke").is_some() {
        let project = output.join("cases/saved/project");
        let mut saved = Replay::new(&project, &output.join("events/game-saved"), super::DIMS, Some(&replay.ui.gpu))?;
        open(&mut saved, SCENE)?;
        frame(&mut saved, &output, report, "saved", &[([128, 114], [255, 0, 0])], false, &mut errors)?;
        fallback_project(&saved, &output, "saved")?;
    } else {
        errors.push("saved Game capture requires Table B completion".into());
    }
    if !errors.is_empty() { return Err(errors.join(" | ").into()); }
    Ok(())
}

fn frame(replay: &mut Replay, output: &Path, report: &mut Value, name: &str, samples: Samples, camera_only: bool, errors: &mut Vec<String>) -> VerifyResult {
    let ui = &mut replay.ui;
    let mut pipeline = ui.app.world.get_resource::<me_render::RenderPipelineAsset>().copied().unwrap_or_default();
    pipeline.render_scale = 1.;
    ui.app.world.insert_resource(pipeline);
    let slot = UiRect { x: 0., y: 0., width: 320., height: 180. };
    let (scene, w, h) = ui.compositor.prepare_game_capture(&mut ui.app, &mut ui.state, slot).ok_or("Editor Game unavailable")?;
    assert_eq!([w, h], [320, 180]);
    let (image, stats) = ui.compositor.capture_prepared_game_with_stats(&scene, w, h)?;
    let uploads = stats.tilemap.uploaded_chunks;
    let path = output.join(format!("{name}.png"));
    image.save(&path)?;
    let rows: Vec<_> = samples.iter().map(|&([x, y], [r, g, b])| {
        let expected = [r, g, b, 255];
        let actual = image.get_pixel(x, y).0;
        if actual != expected { errors.push(format!("{name} ({x},{y}) {actual:?} != {expected:?}")); }
        json!({"point": [x, y], "rgba": actual, "expected": expected})
    }).collect();
    if camera_only && uploads != 0 { errors.push(format!("{name}: camera move uploaded {uploads} chunks")); }
    report["uploaded_chunks"][name] = json!(uploads);
    report["frames"][name] = json!({"file": format!("{name}.png"), "size": [w, h], "sha256": hash(&path)?, "samples": rows});
    Ok(())
}

fn fallback_project(replay: &Replay, output: &Path, name: &str) -> VerifyResult {
    let base = if name == "default" { output.to_owned() } else { output.join("cases").join(name) };
    let root = base.join("missing-page/project");
    copy_fixture(&base.join("project").join(PACK), &root.join(PACK))?;
    bake_sprite_atlases(&root, false)?;
    let index = SpriteAssetIndex::scan(&root)?;
    let catalog = SpriteAtlasCatalog::open(&root, &index)?;
    let red = replay.asset(RED);
    let (atlas, slice) = catalog.lookup(SpriteKey { guid: red.sprite_guid, slice_id: red.sprite_slice_id }).ok_or("baked isometric Red slice missing")?;
    let page = catalog.page_path(atlas, slice.page_index).ok_or("baked isometric page missing")?;
    fs::remove_file(page)?;
    Ok(())
}
