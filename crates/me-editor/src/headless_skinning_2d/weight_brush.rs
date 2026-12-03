//! Independent acceptance replay for the Scene weight brush.
use super::*;
use me_asset::{AssetMeta, BoneWeight2D, ImporterKind, SpriteRig2DAsset};
use std::{panic::{AssertUnwindSafe, catch_unwind}, path::PathBuf};
use winit::event::ElementState;

#[path = "weight_brush_replay.rs"]
mod replay;

const DEVICE: [u32; 2] = [880, 640];
const EPS: f32 = 1e-6;
const POSITIONS: [[f32; 2]; 6] = [[0., 0.], [8., 0.], [16., 0.], [0., 8.], [8., 8.], [16., 8.]];
const BEFORE: [Slots; 6] = [ROOT, HALF, FOREARM, ROOT, HALF, FOREARM];
const AFTER: [Slots; 6] = [HALF, [(1, 0.25), (2, 0.75), EMPTY, EMPTY], FOREARM, ROOT, HALF, FOREARM];
const EMPTY: (u32, f32) = (0, 0.);
const ROOT: Slots = [(1, 1.), EMPTY, EMPTY, EMPTY];
const FOREARM: Slots = [(2, 1.), EMPTY, EMPTY, EMPTY];
const HALF: Slots = [(1, 0.5), (2, 0.5), EMPTY, EMPTY];
type Slots = [(u32, f32); 4];

pub(super) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let mut report = json!({"schema_version": 1, "vertices": [], "failures": [], "checks": {}, "scene": {}, "game_size": SIZE});
    let mut failures = Vec::new();
    let result = guarded(|| run(&output, &mut report, &mut failures));
    if let Err(error) = result { failures.push(json!({"id": "setup", "error": error})); }
    for id in ["WB-01", "WB-02", "WB-03"] {
        if report["checks"][id].is_null() { report["checks"][id] = json!({"passed": false, "error": "replay did not reach this check"}); }
    }
    report["passed"] = json!(failures.is_empty());
    report["failures"] = json!(failures);
    write_json(&output.join("report.json"), &report)?;
    if !failures.is_empty() { return Err(format!("{} weight brush checks failed, see {}", failures.len(), output.join("report.json").display()).into()); }
    Ok(())
}

fn run(output: &Path, report: &mut Value, failures: &mut Vec<Value>) -> VerifyResult {
    let source = std::env::current_dir()?.join(PACK).canonicalize()?;
    assert!(!output.starts_with(&source), "verification output must be outside the fixture source");
    let before = project_copy(&source, &output.join("before"))?;
    let after = project_copy(&source, &output.join("after"))?;
    fs::create_dir(output.join("scene"))?;
    let mut editor = Verification::with_dimensions(&before, DEVICE)?;
    let info = editor.gpu.adapter.get_info();
    let adapter = json!({"name": info.name, "backend": format!("{:?}", info.backend), "vendor": info.vendor, "device": info.device});
    report["adapter"] = adapter.clone();
    let gpu = editor.gpu.clone();
    record(report, failures, "before", |_| game_frames(&mut editor, &before, &adapter));
    record(report, failures, "WB-01", |report| replay::math(&source, output, &gpu, report));
    record(report, failures, "WB-02", |report| replay::history(&after, output, &gpu, report));
    record(report, failures, "after", |_| game_frames(&mut Verification::with_gpu(&after, DEVICE, gpu.clone()), &after, &adapter));
    record(report, failures, "WB-03", |report| replay::faults(&source, output, &gpu, report));
    Ok(())
}

fn guarded(run: impl FnOnce() -> VerifyResult) -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(error) => Err(error.downcast_ref::<String>().cloned().or_else(|| error.downcast_ref::<&str>().map(|text| (*text).into())).unwrap_or_else(|| "verification panicked".into())),
    }
}

fn record(report: &mut Value, failures: &mut Vec<Value>, id: &str, run: impl FnOnce(&mut Value) -> VerifyResult) {
    match guarded(|| run(report)) {
        Ok(()) => report["checks"][id] = json!({"passed": true}),
        Err(error) => {
            report["checks"][id] = json!({"passed": false, "error": error});
            failures.push(json!({"id": id, "error": error}));
        }
    }
}

fn project_copy(source: &Path, folder: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    fs::create_dir(folder)?;
    let project = folder.join("project");
    copy_fixture(source, &project.join(PACK))?;
    me_asset::bake_sprite_atlases(&project, false)?;
    Ok(project)
}

fn write_json(path: &Path, value: &Value) -> VerifyResult {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn game_frames(editor: &mut Verification, project: &Path, adapter: &Value) -> VerifyResult {
    layout(editor, 260., false, "timeline");
    open(editor, project, "Bend")?;
    editor.state.game_maximize_on_play = false;
    click(editor, "PlayButton");
    click(editor, "PauseButton");
    let out = project.parent().ok_or("snapshot parent is missing")?;
    for tick in [0_u32, 30] {
        let steps = editor.app.world.resource::<AnimationRuntime2D>().steps();
        for _ in steps..u64::from(tick) { click(editor, "StepButton"); }
        let owner = editor.entity(OWNER);
        let runtime = editor.app.world.resource::<AnimationRuntime2D>();
        let observed_tick = runtime.frame(owner).and_then(|frame| frame.tick);
        let steps = runtime.steps();
        assert_eq!(observed_tick, Some(f64::from(tick)));
        assert_eq!(steps, u64::from(tick));
        let frame = game(editor, SIZE)?;
        assert_eq!(frame.dimensions(), (SIZE[0], SIZE[1]));
        frame.save(out.join(format!("editor-f{tick}.png")))?;
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: 2, rect: slot(SIZE) });
        let (_, _, view) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let (scene, _, _) = view.ok_or("Game viewport unavailable")?;
        let arm = scene.sprites.iter().find(|sprite| sprite.sprite_slice_id == 5 && sprite.sprite_path.ends_with("Sprites/TwoJointArm.png")).ok_or("Game arm unavailable")?;
        let geometry = editor.compositor.scene_renderer.evaluate_sprite_skin(&scene, arm.entity).ok_or("Game skin geometry unavailable")?;
        let vertices: Vec<_> = geometry.vertices.iter().map(|vertex| vertex.world_position.to_array()).collect();
        let reference = me_render::sprite_assets::SpriteReference { guid: arm.sprite_guid, path: arm.sprite_path.clone(), slice_id: arm.sprite_slice_id };
        let atlas = editor.compositor.sprite_atlas_binding(&reference).map(|atlas| json!({"guid": atlas.guid.to_string(), "generation": atlas.generation, "page": atlas.page}));
        write_json(&out.join(format!("editor-f{tick}.json")), &json!({"adapter": adapter, "steps": steps, "targets": [
            {"name": ARM, "slot": 1, "tick": observed_tick, "vertices": vertices, "rect_px": geometry.texture.rect_px, "atlas": atlas}
        ]}))?;
    }
    Ok(())
}

fn hash(path: &Path) -> Result<String, std::io::Error> { Ok(blake3::hash(&fs::read(path)?).to_hex().to_string()) }

fn asset_evidence(path: &Path, asset: &SpriteRig2DAsset) -> Result<Value, Box<dyn std::error::Error>> {
    let meta = AssetMeta::read(path, &format!("{PACK}/{RIG}"), ImporterKind::SpriteRig2D)?;
    Ok(json!({"hash_algorithm": "blake3", "rig_hash": hash(path)?, "meta_hash": hash(&AssetMeta::sidecar_path(path))?, "guid": meta.guid.to_string(),
        "skeleton": asset.skeleton, "indices": asset.mesh.indices, "positions": asset.mesh.vertices.iter().map(|vertex| vertex.pos_px).collect::<Vec<_>>(),
        "uv": asset.mesh.vertices.iter().map(|vertex| vertex.local_uv(asset.mesh.reference_size_px)).collect::<Vec<_>>(), "weights": weights(asset)}))
}

fn weights(asset: &SpriteRig2DAsset) -> Vec<Slots> {
    asset.mesh.vertices.iter().map(|vertex| vertex.influences.map(|slot| (slot.joint_id, slot.weight))).collect()
}

fn near(actual: f32, expected: f32) { assert!((actual - expected).abs() <= EPS, "expected {expected}, observed {actual}"); }

fn assert_slots(actual: &[Slots], expected: &[Slots]) {
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().flatten().zip(expected.iter().flatten()) {
        assert_eq!(actual.0, expected.0);
        near(actual.1, expected.1);
    }
}

fn set_weights(asset: &mut SpriteRig2DAsset, index: usize, slots: Slots) {
    asset.mesh.vertices[index].influences = slots.map(|(joint_id, weight)| BoneWeight2D { joint_id, weight });
}
